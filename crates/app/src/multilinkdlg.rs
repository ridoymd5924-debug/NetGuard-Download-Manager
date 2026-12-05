//! Downloads → MultiLink (NetGuard's own): download over several network adapters at once.
//!
//! The window turns MultiLink on, lists the computer's adapters to choose from, and shows what
//! the downloads running now carry through each: its speed, a bar for its share of the combined
//! speed, and the total. The engine does the work (`mdm_engine::multilink`); this is the choice
//! and the meter. The figures are those of the downloads running now: they start again with
//! the next download.
//!
//! MultiLink adds speed only where each adapter reaches the internet by a line of its own
//! (Ethernet and a phone's USB tethering, say). Two adapters on the same router share its line.
//! The window says so, and never promises a combined speed.

use std::time::{Duration, Instant};

use egui::{Rect, vec2};
use mdm_engine::LinkStat;
use mdm_engine::net::Adapter;

use crate::dialogs::{Outcome, grow_extra, grow_to, window};
use crate::model;
use crate::settings::Settings;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_DISABLED, LIGHT_TEXT, MUTED, r, text};

/// Rows of adapters shown (a computer rarely has more that can carry a download).
const ROWS_MAX: usize = 8;
/// A row's height, in English pixels.
const ROW: f32 = 22.0;
const WIDTH: f32 = 440.0;
/// Lines the note at the bottom is planned for (a longer translation grows the window).
const NOTE_LINES: usize = 4;

/// What OK saves.
pub struct MultiLinkChoice {
    pub on: bool,
    pub adapters: Vec<String>,
}

pub struct MultiLinkDialog {
    on: bool,
    chosen: Vec<String>,
    /// The computer's adapters, read again every 2 s.
    adapters: Option<(Instant, Vec<Adapter>)>,
}

/// One row of the list: an adapter, or a chosen one that is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    name: String,
    /// Its address (IPv4 first), when it has one.
    ip: Option<String>,
    /// It is on this computer now.
    present: bool,
}

/// What the status line says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    /// One adapter is pinned for every connection (Options → Proxy / Socks): no MultiLink.
    Pinned,
    Off,
    /// On, with fewer than two usable networks chosen.
    TooFew,
    /// On with `n` usable networks; no download uses them just now.
    Ready(usize),
    /// `n` networks carrying downloads now.
    Combining(usize),
}

/// The list of adapters: each of the computer's that has an address (or is chosen), then the
/// chosen ones that aren't there.
fn rows(adapters: &[Adapter], chosen: &[String]) -> Vec<Row> {
    let is_chosen = |name: &str| chosen.iter().any(|c| c.eq_ignore_ascii_case(name));
    let mut out: Vec<Row> = adapters
        .iter()
        .filter_map(|a| {
            let ip =
                a.v4.first()
                    .map(ToString::to_string)
                    .or_else(|| a.v6.first().map(ToString::to_string));
            (ip.is_some() || is_chosen(&a.name)).then(|| Row {
                name: a.name.clone(),
                ip,
                present: true,
            })
        })
        .collect();
    for name in chosen {
        if !out.iter().any(|row| row.name.eq_ignore_ascii_case(name)) {
            out.push(Row {
                name: name.clone(),
                ip: None,
                present: false,
            });
        }
    }
    out
}

/// Choose or drop `name` (adapter names compare without regard to case, as the system does).
fn set_chosen(chosen: &mut Vec<String>, name: &str, on: bool) {
    let at = chosen.iter().position(|c| c.eq_ignore_ascii_case(name));
    match (on, at) {
        (true, None) => chosen.push(name.to_owned()),
        (false, Some(i)) => {
            chosen.remove(i);
        }
        _ => {}
    }
}

/// How many of `rows` can be combined now: chosen, there, and with an address.
fn usable(rows: &[Row], chosen: &[String]) -> usize {
    rows.iter()
        .filter(|row| row.present && row.ip.is_some())
        .filter(|row| chosen.iter().any(|c| c.eq_ignore_ascii_case(&row.name)))
        .count()
}

fn status(on: bool, pinned: bool, usable: usize, carrying: usize) -> Status {
    if pinned {
        Status::Pinned
    } else if !on {
        Status::Off
    } else if usable < 2 {
        Status::TooFew
    } else if carrying > 0 {
        Status::Combining(carrying)
    } else {
        Status::Ready(usable)
    }
}

/// The statistics of every running download's links, added up by network name.
pub fn merge(all: impl IntoIterator<Item = Vec<LinkStat>>) -> Vec<LinkStat> {
    let mut out: Vec<LinkStat> = Vec::new();
    for stat in all.into_iter().flatten() {
        match out.iter_mut().find(|o| o.label == stat.label) {
            Some(o) => {
                o.bytes += stat.bytes;
                o.speed += stat.speed;
                o.connections += stat.connections;
                o.up |= stat.up;
                o.failures = o.failures.max(stat.failures);
            }
            None => out.push(stat),
        }
    }
    out
}

/// `speed` as a share of `total`, 0 to 1 (0 while nothing moves).
fn share(speed: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (speed as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

impl MultiLinkDialog {
    pub fn new(s: &Settings) -> Self {
        MultiLinkDialog {
            on: s.multilink,
            chosen: s.multilink_adapters.clone(),
            adapters: None,
        }
    }

    /// `Done(choice)` on OK. `pinned`: one adapter is chosen for every connection (Options →
    /// Proxy / Socks). `live`: the running downloads' links ([`merge`]).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        pinned: bool,
        live: &[LinkStat],
    ) -> Outcome<MultiLinkChoice> {
        let stale = self
            .adapters
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(2));
        if stale {
            self.adapters = Some((Instant::now(), crate::netwatch::adapters()));
        }
        // The meters move while the window is open, whether or not the pointer does.
        ctx.request_repaint_after(Duration::from_millis(500));
        let known: &[Adapter] = self
            .adapters
            .as_ref()
            .map(|(_, a)| a.as_slice())
            .unwrap_or_default();
        let list = rows(known, &self.chosen);
        let shown = list.len().clamp(1, ROWS_MAX);
        let ready = usable(&list, &self.chosen);
        let carrying = live.iter().filter(|s| s.bytes > 0 || s.speed > 0).count();
        let state = status(self.on, pinned, ready, carrying);
        let total: u64 = live.iter().map(|s| s.speed).sum();
        let carried: u64 = live.iter().map(|s| s.bytes).sum();
        let carried_by = |name: &str| live.iter().find(|s| s.label.eq_ignore_ascii_case(name));
        let extra = grow_extra(ctx, "multilink-note");
        let sep = 62.0 + ROW * shown as f32;
        let height = sep + 179.0 + extra;
        window(
            ctx,
            "multilink",
            "NetGuard MultiLink",
            [WIDTH, height],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::checkbox_light(
                    ui,
                    o + vec2(11.0, 11.0),
                    &mut self.on,
                    "Use several networks at once (MultiLink)",
                    !pinned,
                );
                let enabled = self.on && !pinned;
                let label_color = if enabled {
                    LIGHT_TEXT()
                } else {
                    LIGHT_DISABLED()
                };
                // i18n: MultiLink window: the list of network adapters to combine
                text(
                    &p,
                    o.x + 11.0,
                    o.y + 47.0,
                    crate::i18n::t("Networks to combine:"),
                    label_color,
                );
                for (i, row) in list.iter().take(ROWS_MAX).enumerate() {
                    let y = 56.0 + ROW * i as f32;
                    let mut on = self
                        .chosen
                        .iter()
                        .any(|c| c.eq_ignore_ascii_case(&row.name));
                    let caption = match &row.ip {
                        Some(ip) => format!("{} \u{2014} {ip}", row.name),
                        None => crate::i18n::fmt(
                            // i18n: MultiLink window: a chosen network that has no address now (unplugged, a phone gone); {adapter} its name
                            crate::i18n::t("{adapter} (not connected)"),
                            &[("adapter", &row.name)],
                        ),
                    };
                    let clicked = winui::checkbox_light_until(
                        ui,
                        o + vec2(27.0, y),
                        &mut on,
                        &caption,
                        enabled && row.present,
                        Some(o.x + 262.0),
                    )
                    .clicked();
                    if clicked {
                        set_chosen(&mut self.chosen, &row.name, on);
                    }
                    // What it carries now: its share of the combined speed, and its own speed.
                    if let Some(stat) = carried_by(&row.name) {
                        winui::progress_bar(
                            &p,
                            Rect::from_min_size(o + vec2(272.0, y + 4.0), vec2(80.0, 8.0)),
                            Some(share(stat.speed, total)),
                            0.0,
                        );
                        let color = if stat.up {
                            LIGHT_TEXT()
                        } else {
                            LIGHT_DISABLED()
                        };
                        winui::text_right(
                            &p,
                            o.x + 429.0,
                            o.y + y + 13.0,
                            &model::rate(stat.speed as f64),
                            color,
                        );
                    }
                }
                if list.is_empty() {
                    text(
                        &p,
                        o.x + 27.0,
                        o.y + 69.0,
                        // i18n: MultiLink window: no network adapter with an address was found
                        crate::i18n::t("No network is connected."),
                        MUTED(),
                    );
                }
                winui::etched_h(&p, o.x + 11.0, o.y + sep, 418.0);
                // The meters.
                text(
                    &p,
                    o.x + 11.0,
                    o.y + sep + 18.0,
                    // i18n: MultiLink window: the speed of all the networks together, then the figure
                    crate::i18n::t("Combined speed:"),
                    LIGHT_TEXT(),
                );
                text(
                    &p,
                    o.x + 130.0,
                    o.y + sep + 18.0,
                    &model::rate(total as f64),
                    LIGHT_TEXT(),
                );
                text(
                    &p,
                    o.x + 11.0,
                    o.y + sep + 34.0,
                    // i18n: MultiLink window: how much of the downloads running now came through the networks, then the figure
                    crate::i18n::t("Received through them:"),
                    LIGHT_TEXT(),
                );
                text(
                    &p,
                    o.x + 130.0,
                    o.y + sep + 34.0,
                    &model::size(carried),
                    LIGHT_TEXT(),
                );
                let line = match state {
                    Status::Pinned => crate::i18n::fmt(
                        // i18n: MultiLink window: status: one network adapter is chosen for everything in Options, so nothing is combined
                        crate::i18n::t(
                            "One network is chosen in Options \u{2192} Proxy / Socks: MultiLink is not used.",
                        ),
                        &[],
                    ),
                    Status::Off => crate::i18n::fmt(
                        // i18n: MultiLink window: status: switched off
                        crate::i18n::t("MultiLink is off: the system chooses the route."),
                        &[],
                    ),
                    Status::TooFew => crate::i18n::fmt(
                        // i18n: MultiLink window: status: on, but fewer than two networks are chosen
                        crate::i18n::t("Choose at least two connected networks."),
                        &[],
                    ),
                    Status::Ready(n) => crate::i18n::fmt(
                        // i18n: MultiLink window: status: ready; new downloads will use {n} networks at once
                        crate::i18n::t("Ready: new downloads use {n} networks at once."),
                        &[("n", &n.to_string())],
                    ),
                    Status::Combining(n) => crate::i18n::fmt(
                        // i18n: MultiLink window: status: {n} networks are carrying downloads now
                        crate::i18n::t("Combining {n} networks now."),
                        &[("n", &n.to_string())],
                    ),
                };
                let colour = if matches!(state, Status::Combining(_) | Status::Ready(_)) {
                    LIGHT_TEXT()
                } else {
                    MUTED()
                };
                text(&p, o.x + 11.0, o.y + sep + 54.0, &line, colour);
                // What it can and can't do.
                let note = crate::i18n::t(
                    // i18n: MultiLink window: a note under the status
                    "A second network adds speed only when it reaches the internet by its own line, such as Ethernet with a phone tethered over USB. Two networks on the same router share one line. The server must also allow downloading in parts.",
                );
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + sep + 76.0,
                    note,
                    MUTED(),
                    o.x + 429.0,
                    13.0,
                );
                grow_to(ui.ctx(), "multilink-note", lines, NOTE_LINES);
                let o = o + vec2(0.0, extra);
                let ok = winui::button_light(
                    ui,
                    r(o, WIDTH - 11.0 - 73.0 - 8.0 - 73.0, sep + 146.0, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    true,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, WIDTH - 11.0 - 73.0, sep + 146.0, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done(MultiLinkChoice {
                        on: self.on,
                        adapters: self.chosen.clone(),
                    })
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, v4: Option<[u8; 4]>) -> Adapter {
        Adapter {
            name: name.into(),
            index: 1,
            v4: v4.into_iter().map(Into::into).collect(),
            v6: Vec::new(),
            local_only: Vec::new(),
        }
    }

    fn stat(label: &str, bytes: u64, speed: u64) -> LinkStat {
        LinkStat {
            label: label.into(),
            bytes,
            speed,
            connections: 2,
            up: true,
            failures: 0,
        }
    }

    #[test]
    fn the_list_has_connected_adapters_and_chosen_ones_that_are_gone() {
        let adapters = [
            adapter("Ethernet", Some([192, 168, 1, 5])),
            adapter("VPN off", None),
        ];
        let chosen = vec!["Wi-Fi".to_owned()];
        let list = rows(&adapters, &chosen);
        let names: Vec<&str> = list.iter().map(|r| r.name.as_str()).collect();
        // An adapter with no address isn't offered; a chosen one that is gone stays.
        assert_eq!(names, ["Ethernet", "Wi-Fi"]);
        assert!(list[0].present);
        assert_eq!(list[0].ip.as_deref(), Some("192.168.1.5"));
        assert!(!list[1].present);
        assert!(list[1].ip.is_none());
    }

    #[test]
    fn a_chosen_adapter_with_no_address_stays_listed_but_is_not_usable() {
        let adapters = [
            adapter("Phone", None),
            adapter("Ethernet", Some([10, 0, 0, 2])),
        ];
        let chosen = vec!["Phone".to_owned(), "Ethernet".to_owned()];
        let list = rows(&adapters, &chosen);
        assert_eq!(list.len(), 2);
        assert_eq!(usable(&list, &chosen), 1);
    }

    #[test]
    fn choosing_is_by_name_without_regard_to_case_and_never_repeats() {
        let mut chosen = Vec::new();
        set_chosen(&mut chosen, "Ethernet", true);
        set_chosen(&mut chosen, "ethernet", true);
        set_chosen(&mut chosen, "Wi-Fi", true);
        assert_eq!(chosen, ["Ethernet", "Wi-Fi"]);
        set_chosen(&mut chosen, "ETHERNET", false);
        assert_eq!(chosen, ["Wi-Fi"]);
        set_chosen(&mut chosen, "Nothing", false);
        assert_eq!(chosen, ["Wi-Fi"]);
    }

    #[test]
    fn the_status_follows_the_choice_and_what_is_running() {
        assert_eq!(status(true, true, 3, 2), Status::Pinned);
        assert_eq!(status(false, false, 3, 0), Status::Off);
        assert_eq!(status(true, false, 1, 0), Status::TooFew);
        assert_eq!(status(true, false, 0, 0), Status::TooFew);
        assert_eq!(status(true, false, 2, 0), Status::Ready(2));
        assert_eq!(status(true, false, 2, 2), Status::Combining(2));
    }

    #[test]
    fn running_downloads_are_added_up_by_network() {
        let merged = merge([
            vec![stat("Ethernet", 100, 10), stat("Wi-Fi", 50, 5)],
            vec![stat("Wi-Fi", 25, 5)],
            Vec::new(),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!((merged[0].bytes, merged[0].speed), (100, 10));
        assert_eq!((merged[1].bytes, merged[1].speed), (75, 10));
        assert_eq!(merged[1].connections, 4);
    }

    #[test]
    fn a_network_is_down_only_when_every_download_sees_it_down() {
        let mut down = stat("Wi-Fi", 0, 0);
        down.up = false;
        down.failures = 3;
        let merged = merge([vec![down.clone()], vec![stat("Wi-Fi", 1, 1)]]);
        assert!(merged[0].up);
        assert_eq!(merged[0].failures, 3);
        assert!(!merge([vec![down]])[0].up);
    }

    #[test]
    fn a_share_is_a_fraction_of_the_total() {
        assert_eq!(share(0, 0), 0.0);
        assert_eq!(share(50, 100), 0.5);
        assert_eq!(share(100, 100), 1.0);
        assert_eq!(share(200, 100), 1.0);
    }
}
