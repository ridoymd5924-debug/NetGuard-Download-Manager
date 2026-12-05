//! NetGuard MultiLink: one download over several adapters at once (`mdm_engine::multilink`).
//!
//! The lab server stands in for the internet and, on this computer's loopback, 127.0.0.2 and
//! 127.0.0.3 stand for two adapters' addresses (Windows and Linux answer on all of 127/8; macOS
//! doesn't, so those tests return there). `loopback_too` binds what is otherwise left unbound.
//! On Windows a link binds its address, so the server sees each link's own source address; on
//! Linux every link is the device `lo`, so only the bytes each link carried tell them apart.
//!
//! These prove the engine's use of several bound clients: that a download is completed, in order
//! and whole, through them; that a failing link is left to the others; and that without two
//! usable links, or without ranges, a download goes the ordinary way. They can't prove that two
//! real adapters add up to more speed: that depends on the server, the networks and the routes.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use mdm_engine::download::State;
use mdm_engine::net::Binding;
use mdm_engine::{Destination, Download, LinkStat, Options, Request, Route};
use mdm_labserver::{Config, LabServer, content};

fn bound(name: &str, v4: [u8; 4]) -> Route {
    Route::Bound(Arc::new(Binding {
        label: name.into(),
        name: "lo".into(),
        index: 1,
        v4: Some(v4.into()),
        v6: None,
        loopback_too: true,
    }))
}

/// An adapter that doesn't exist: nothing can bind its address (TEST-NET-1, never assigned).
fn missing(name: &str) -> Route {
    Route::Bound(Arc::new(Binding {
        label: name.into(),
        name: "mdm-test-no-such-adapter".into(),
        index: 0xfff0,
        v4: Some([192, 0, 2, 77].into()),
        v6: None,
        loopback_too: true,
    }))
}

/// Two adapters, as the lab's loopback has them.
fn pair() -> Vec<Route> {
    vec![
        bound("link A", [127, 0, 0, 2]),
        bound("link B", [127, 0, 0, 3]),
    ]
}

fn options(links: Vec<Route>) -> Options {
    Options {
        route: links.first().cloned().unwrap_or_default(),
        links,
        max_connections: 4,
        retry_delay: Duration::from_millis(50),
        ..Options::default()
    }
}

fn get(url: String, dir: &std::path::Path) -> Request {
    Request {
        url: url.parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.to_owned()),
    }
}

/// Run a download to its end and return its final per-link statistics (they go with the
/// download when `wait` ends it) and the file.
async fn run(req: Request, opts: Options) -> (Vec<LinkStat>, Vec<u8>) {
    let download = Download::start(req, opts);
    while !matches!(
        download.snapshot().state,
        State::Done | State::Failed | State::Cancelled
    ) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Every byte is counted before the download is Done: these are the final figures.
    let stats = download.link_stats();
    let out = download.wait().await.expect("the download finishes");
    (stats, std::fs::read(&out.path).unwrap())
}

fn expected(seed: u64, len: usize) -> Vec<u8> {
    let mut want = vec![0; len];
    content::fill(seed, 0, &mut want);
    want
}

fn peers(lab: &LabServer) -> Vec<IpAddr> {
    let mut seen: Vec<IpAddr> = lab.log().iter().map(|e| e.peer.ip()).collect();
    seen.sort();
    seen.dedup();
    seen
}

#[tokio::test]
async fn one_download_through_two_links_is_whole_and_uses_both() {
    if cfg!(target_os = "macos") || cfg!(windows) {
        return;
    }
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/4M/multi.bin?seed=501&rate=2M");
    let (stats, data) = run(get(url, dir.path()), options(pair())).await;
    assert!(
        data == expected(501, 4 << 20),
        "the file differs from what the server generated"
    );
    assert_eq!(stats.len(), 2, "{stats:?}");
    assert_eq!(stats[0].label, "link A");
    assert_eq!(stats[1].label, "link B");
    assert!(
        stats.iter().all(|s| s.bytes > 0),
        "every link carried part of the file: {stats:?}"
    );
    assert_eq!(
        stats.iter().map(|s| s.bytes).sum::<u64>(),
        4 << 20,
        "the links together carried the file exactly once: {stats:?}"
    );
    // Windows binds each link's address: the server saw both as its clients.
    if cfg!(windows) {
        let seen = peers(&lab);
        let a: IpAddr = "127.0.0.2".parse().unwrap();
        let b: IpAddr = "127.0.0.3".parse().unwrap();
        assert!(seen.contains(&a), "{seen:?}");
        assert!(seen.contains(&b), "{seen:?}");
    }
}

#[tokio::test]
async fn a_link_that_cannot_connect_is_left_to_the_others() {
    if cfg!(target_os = "macos") || cfg!(windows) {
        return;
    }
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/2M/dead.bin?seed=502&rate=2M");
    let links = vec![bound("good", [127, 0, 0, 2]), missing("gone")];
    let (stats, data) = run(get(url, dir.path()), options(links)).await;
    assert!(
        data == expected(502, 2 << 20),
        "the file differs from what the server generated"
    );
    // The link that is gone may have been skipped at the start (then no statistics: one link
    // is the ordinary download), or tried and left; in both cases the good one did the work.
    if let [good, gone] = stats.as_slice() {
        assert_eq!(good.bytes, 2 << 20, "{stats:?}");
        assert_eq!(gone.bytes, 0, "{stats:?}");
        assert!(gone.failures >= 1, "{stats:?}");
    }
}

#[tokio::test]
async fn with_one_usable_link_the_download_goes_the_ordinary_way() {
    if cfg!(target_os = "macos") {
        return;
    }
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/1M/single.bin?seed=503");
    let one = vec![bound("only", [127, 0, 0, 2])];
    let (stats, data) = run(get(url, dir.path()), options(one)).await;
    assert!(data == expected(503, 1 << 20));
    assert!(stats.is_empty(), "no MultiLink with one link: {stats:?}");
}

#[tokio::test]
async fn with_no_links_nothing_changes() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/1M/off.bin?seed=504");
    let (stats, data) = run(get(url, dir.path()), Options::default()).await;
    assert!(data == expected(504, 1 << 20));
    assert!(stats.is_empty());
}

#[tokio::test]
async fn a_server_without_ranges_is_downloaded_whole_on_one_connection() {
    if cfg!(target_os = "macos") {
        return;
    }
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/2M/norange.bin?seed=505&no_range=1");
    let (stats, data) = run(get(url, dir.path()), options(pair())).await;
    assert!(
        data == expected(505, 2 << 20),
        "the file differs from what the server generated"
    );
    // One connection, one link: whatever the other was offered, it carried nothing.
    let carrying = stats.iter().filter(|s| s.bytes > 0).count();
    assert!(carrying <= 1, "{stats:?}");
}

#[tokio::test]
async fn a_paused_multilink_download_resumes_whole() {
    if cfg!(target_os = "macos") {
        return;
    }
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/4M/resume.bin?seed=506&rate=1M");
    let first = Download::start(get(url, dir.path()), options(pair()));
    // Until part of it is on the disk, then pause.
    let state_file = loop {
        let snapshot = first.snapshot();
        if let Some(file) = snapshot.file.clone()
            && snapshot.downloaded > (512 << 10)
        {
            break mdm_engine::state::state_path(&file);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    first.cancel();
    assert!(first.wait().await.is_err(), "cancelled");
    // The state is saved when a download stops; resume it through the same two links.
    let second = Download::resume(state_file, Default::default(), options(pair()))
        .expect("the state file resumes");
    let out = second.wait().await.expect("the resumed download finishes");
    let data = std::fs::read(&out.path).unwrap();
    assert!(
        data == expected(506, 4 << 20),
        "the resumed file differs from what the server generated"
    );
}
