//! NetGuard MultiLink: one download over several network adapters at once.
//!
//! The download engine already splits a file into segments that connections fetch with HTTP
//! range requests, and an idle connection takes over half of the largest segment still being
//! fetched (work stealing, `planner`). MultiLink adds one thing to that: each connection is
//! *placed* on one of the chosen adapters (a `reqwest::Client` bound to it, `net::bind_client`),
//! so the segments are fetched through several adapters at the same time. A faster adapter
//! finishes its segments sooner and so takes more of them: the split follows the speeds without
//! being told them.
//!
//! This module is only the bookkeeping of that: which adapter a connection goes on
//! ([`Links::lease`]), what each adapter carried ([`LinkStat`]), and which adapter is resting
//! after repeated failures. It opens no connection itself.
//!
//! What MultiLink can't do: add bandwidth that isn't there. Two adapters that reach the internet
//! through the same router share its line; a server may limit one client. Combined speed is
//! therefore never promised; the per-adapter statistics show what each one really carried.
//!
//! Placement of a connection (`Links::lease`): the adapter with the lowest
//! `(connections + 1) / speed`, resting adapters left out unless all rest. An adapter whose
//! measured speed is still unknown (or very low) counts with a floor of a quarter of an even
//! share, so a slow start never starves it of the connections that would show its speed.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::net::Route;

/// Failures in a row (connection errors, timeouts, truncated bodies) after which an adapter rests.
const DOWN_AFTER: u32 = 3;
/// How long a resting adapter gets no new connections (the others carry the download). Then it
/// is tried again: a phone's USB tether comes back, a cable is plugged in.
const REST: Duration = Duration::from_secs(20);
/// A speed is measured over at least this long.
const SAMPLE: Duration = Duration::from_millis(500);
/// How much of a speed is the newest sample's (the rest is the speed before).
const SMOOTH: f64 = 0.5;
/// The share of an even split an adapter counts with at least when placing connections.
const FLOOR: f64 = 0.25;

struct Sampler {
    at: Instant,
    bytes: u64,
    /// Bytes/s, smoothed.
    speed: f64,
}

struct Link {
    label: String,
    /// The adapter this link is bound to (for the display: its label and address).
    route: Route,
    client: reqwest::Client,
    /// Bytes received through it (whatever was claimed for the file).
    bytes: AtomicU64,
    /// Connections placed on it now.
    active: AtomicU32,
    /// Failures in a row.
    failures: AtomicU32,
    resting_until: Mutex<Option<Instant>>,
    sampler: Mutex<Sampler>,
}

impl Link {
    /// Bytes/s through this link, measured over the last half second or more.
    fn speed(&self) -> f64 {
        let mut s = self.sampler.lock().unwrap();
        let elapsed = s.at.elapsed();
        if elapsed >= SAMPLE {
            let now = self.bytes.load(Ordering::Relaxed);
            let rate = now.saturating_sub(s.bytes) as f64 / elapsed.as_secs_f64();
            s.speed = if rate == 0.0 {
                0.0
            } else if s.speed <= 0.0 {
                rate
            } else {
                SMOOTH * rate + (1.0 - SMOOTH) * s.speed
            };
            s.at = Instant::now();
            s.bytes = now;
        }
        s.speed
    }

    /// Whether it takes new connections (it isn't resting).
    fn up(&self) -> bool {
        match *self.resting_until.lock().unwrap() {
            Some(until) => Instant::now() >= until,
            None => true,
        }
    }
}

/// The adapters one download goes through, each with a client bound to it.
pub struct Links {
    items: Vec<Link>,
}

/// A connection's place on a link: held while it fetches, and released when dropped.
pub struct Lease<'a> {
    link: &'a Link,
    index: usize,
}

impl Lease<'_> {
    /// Which link (its position in [`Links`]).
    pub fn index(&self) -> usize {
        self.index
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.link.active.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What one link carried, for the display.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkStat {
    /// The adapter's name as the system shows it ("Ethernet", "Wi-Fi").
    pub label: String,
    /// Bytes received through it so far.
    pub bytes: u64,
    /// Bytes/s now.
    pub speed: u64,
    /// Connections on it now.
    pub connections: u32,
    /// False while it rests after repeated failures.
    pub up: bool,
    /// Failures in a row.
    pub failures: u32,
}

impl Links {
    /// The links of one download: (name, the adapter, a client bound to it).
    pub fn new(items: Vec<(String, Route, reqwest::Client)>) -> Links {
        Links {
            items: items
                .into_iter()
                .map(|(label, route, client)| Link {
                    label,
                    route,
                    client,
                    bytes: AtomicU64::new(0),
                    active: AtomicU32::new(0),
                    failures: AtomicU32::new(0),
                    resting_until: Mutex::new(None),
                    sampler: Mutex::new(Sampler {
                        at: Instant::now(),
                        bytes: 0,
                        speed: 0.0,
                    }),
                })
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The client bound to link `i`.
    pub(crate) fn client(&self, i: usize) -> &reqwest::Client {
        &self.items[i].client
    }

    /// The adapter link `i` is bound to.
    pub fn route(&self, i: usize) -> &Route {
        &self.items[i].route
    }

    /// Place a connection on the link that should carry the next one. Never fails: when every
    /// link rests the best of them is used anyway (one of them may be back).
    pub fn lease(&self) -> Lease<'_> {
        let speeds: Vec<f64> = self.items.iter().map(Link::speed).collect();
        let fair = speeds.iter().sum::<f64>() / self.items.len().max(1) as f64;
        let floor = (fair * FLOOR).max(1.0);
        let score = |i: usize| {
            (self.items[i].active.load(Ordering::Relaxed) + 1) as f64 / speeds[i].max(floor)
        };
        let best = |only_up: bool| {
            (0..self.items.len())
                .filter(|&i| !only_up || self.items[i].up())
                .min_by(|&a, &b| score(a).total_cmp(&score(b)))
        };
        let index = best(true).or_else(|| best(false)).unwrap_or(0);
        let link = &self.items[index];
        link.active.fetch_add(1, Ordering::Relaxed);
        Lease { link, index }
    }

    /// `n` bytes of the file arrived through link `i`.
    pub fn record(&self, i: usize, n: u64) {
        self.items[i].bytes.fetch_add(n, Ordering::Relaxed);
    }

    /// A request through link `i` worked: its failures in a row start over.
    pub fn succeeded(&self, i: usize) {
        let link = &self.items[i];
        link.failures.store(0, Ordering::Relaxed);
        *link.resting_until.lock().unwrap() = None;
    }

    /// A request through link `i` failed on the network. True when this was the failure that
    /// makes it rest (so that the download can say so once).
    pub fn failed(&self, i: usize) -> bool {
        let link = &self.items[i];
        let failures = link.failures.fetch_add(1, Ordering::Relaxed) + 1;
        if failures >= DOWN_AFTER && link.up() {
            *link.resting_until.lock().unwrap() = Some(Instant::now() + REST);
            return true;
        }
        false
    }

    /// The name of link `i`.
    pub fn label(&self, i: usize) -> &str {
        &self.items[i].label
    }

    /// What each link carried, in the order they were given.
    pub fn stats(&self) -> Vec<LinkStat> {
        self.items
            .iter()
            .map(|l| LinkStat {
                label: l.label.clone(),
                bytes: l.bytes.load(Ordering::Relaxed),
                speed: l.speed() as u64,
                connections: l.active.load(Ordering::Relaxed),
                up: l.up(),
                failures: l.failures.load(Ordering::Relaxed),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client built as the engine builds its own (certificates as the system has them).
    fn client() -> reqwest::Client {
        crate::tls::configure(reqwest::Client::builder())
            .build()
            .expect("a client")
    }

    fn links(n: usize) -> Links {
        Links::new(
            (0..n)
                .map(|i| (format!("link {i}"), Route::Any, client()))
                .collect(),
        )
    }

    /// Give link `i` a known speed (bytes/s) now, without waiting to measure one.
    fn set_speed(l: &Links, i: usize, speed: f64) {
        let mut s = l.items[i].sampler.lock().unwrap();
        s.speed = speed;
        s.at = Instant::now();
        s.bytes = l.items[i].bytes.load(Ordering::Relaxed);
    }

    #[test]
    fn connections_start_spread_evenly() {
        let l = links(2);
        let held: Vec<_> = (0..6).map(|_| l.lease()).collect();
        let picked: Vec<usize> = held.iter().map(Lease::index).collect();
        assert_eq!(picked, [0, 1, 0, 1, 0, 1]);
        let stats = l.stats();
        assert_eq!((stats[0].connections, stats[1].connections), (3, 3));
    }

    #[test]
    fn a_faster_link_takes_more_connections_but_the_slower_keeps_some() {
        let l = links(2);
        set_speed(&l, 0, 9_000_000.0);
        set_speed(&l, 1, 1_000_000.0);
        let held: Vec<_> = (0..10).map(|_| l.lease()).collect();
        let on = |i: usize| held.iter().filter(|h| h.index() == i).count();
        assert!(on(0) > on(1), "{} vs {}", on(0), on(1));
        assert!(on(1) >= 1, "the slow link must keep a connection");
        assert_eq!(on(0) + on(1), 10);
    }

    #[test]
    fn a_released_lease_frees_its_place() {
        let l = links(2);
        let a = l.lease();
        let b = l.lease();
        assert_eq!((a.index(), b.index()), (0, 1));
        drop(a);
        assert_eq!(l.stats()[0].connections, 0);
        // The freed link is the least loaded again.
        assert_eq!(l.lease().index(), 0);
    }

    #[test]
    fn a_link_that_keeps_failing_rests_and_the_other_carries_on() {
        let l = links(2);
        assert!(!l.failed(0));
        assert!(!l.failed(0));
        assert!(l.failed(0), "the third failure in a row makes it rest");
        assert!(!l.stats()[0].up);
        let held: Vec<_> = (0..4).map(|_| l.lease()).collect();
        assert!(held.iter().all(|h| h.index() == 1));
    }

    #[test]
    fn a_success_clears_the_failures_and_the_rest() {
        let l = links(2);
        l.failed(0);
        l.failed(0);
        l.succeeded(0);
        assert_eq!(l.stats()[0].failures, 0);
        // It takes three more to rest.
        assert!(!l.failed(0));
        assert!(!l.failed(0));
        assert!(l.failed(0));
        l.succeeded(0);
        assert!(l.stats()[0].up);
    }

    #[test]
    fn when_every_link_rests_one_is_still_used() {
        let l = links(2);
        for i in 0..2 {
            for _ in 0..DOWN_AFTER {
                l.failed(i);
            }
        }
        assert!(l.stats().iter().all(|s| !s.up));
        // The download isn't left without a connection: single-network fallback.
        let lease = l.lease();
        assert!(lease.index() < 2);
    }

    #[test]
    fn bytes_are_counted_per_link() {
        let l = links(3);
        l.record(0, 100);
        l.record(2, 50);
        l.record(2, 25);
        let bytes: Vec<u64> = l.stats().iter().map(|s| s.bytes).collect();
        assert_eq!(bytes, [100, 0, 75]);
    }

    #[test]
    fn the_speed_follows_the_bytes_and_decays_when_they_stop() {
        let l = links(2);
        l.record(0, 1_000_000);
        std::thread::sleep(SAMPLE + Duration::from_millis(100));
        let first = l.stats()[0].speed;
        assert!(first > 0, "a speed was measured");
        assert_eq!(l.stats()[1].speed, 0);
        // No more bytes: the next samples bring it down.
        std::thread::sleep(SAMPLE + Duration::from_millis(100));
        let second = l.stats()[0].speed;
        assert!(second < first, "{second} vs {first}");
    }
}
