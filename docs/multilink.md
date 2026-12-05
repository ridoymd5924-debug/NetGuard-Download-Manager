# NetGuard MultiLink: the multi-network download engine

MultiLink (Downloads → MultiLink…) downloads **one file through several network adapters at the
same time**: Ethernet with Wi-Fi, Ethernet with a phone tethered over USB, and so on. It is off by
default.

**It does not promise a faster download.** The combined speed depends on the server, on the
adapters, and above all on whether each adapter reaches the internet by a line of its own. Wi-Fi
and Ethernet plugged into the same router share that router's one line; combining them adds
nothing. Wi-Fi from a home router plus a phone's mobile data over USB tethering usually adds up.

## How it works

1. **Adapters.** The window lists the computer's network adapters (`net::adapters()`, the same list
   as Options → Proxy / Socks → Network adapter). You choose which to combine.
2. **A client for each.** When a download starts, the engine builds one HTTP client per chosen
   adapter, each bound to it the way the single-adapter option binds every connection
   (`net::bind_client`: the adapter's address on Windows, its device on Linux, its index on macOS).
   A socket bound to an adapter can't leave through another: no proxy, server or tunnel is needed.
3. **Ranges.** NetGuard's engine already splits a file into segments fetched with HTTP `Range`
   requests, and an idle connection takes over half of the largest segment still being fetched
   (work stealing). The first request tells whether the server takes ranges. Without ranges only
   connection 1 downloads, through the first adapter: MultiLink changes nothing.
4. **Placement.** Each connection, before it asks for its segment, is placed on the adapter with
   the lowest `(connections + 1) / speed` (`multilink::Links::lease`). Speeds are measured per
   adapter over half-second samples; an adapter of unknown or low speed counts with a floor of a
   quarter of an even share, so it keeps the connections that would show how fast it is. Because
   a faster adapter finishes its segments sooner, it also takes more of the file.
5. **Failure.** A connection error, timeout or cut body counts against its adapter. Three in a row
   make the adapter rest for 20 s: its connections are placed on the others and the download goes
   on. A request that works clears the count. If every adapter rests, the best is used anyway:
   one adapter is the ordinary download.
6. **Pause, resume, integrity.** Unchanged: the same part file, resume state and checksum check as
   every download. The resume state does not record adapters; a resumed download is placed again.

Fewer than two usable adapters (one chosen, one gone, none with an address for this server's
address family): the download goes through the first, as without MultiLink, and the event log says
so.

## Using it

Downloads → MultiLink…: tick *Use several networks at once*, tick the networks, OK. The window shows,
for the downloads running now, each network's speed, a bar for its share of the combined speed,
the combined speed, and the bytes received through the networks. Those figures belong to the
downloads running now and start again with the next download; they are not a saved history.

MultiLink is not used while Options → Proxy / Socks → Network adapter pins every connection to one
adapter (the two ask for opposite things); the window says so.

## Comparison with Plexo (the reference)

| | Plexo (TypeScript, Electron) | NetGuard |
|---|---|---|
| Parallel range chunks from a shared queue | yes | yes (before MultiLink: `planner.rs`) |
| Binding a connection to an adapter | `IP_UNICAST_IF` (Windows), `SO_BINDTODEVICE` (Linux), source address (macOS) | address (Windows), `SO_BINDTODEVICE` (Linux), `IP_BOUND_IF` (macOS) |
| Needs a server, proxy, VPN or Wintun | no | no |
| Racing slow chunks on idle connections near the end | yes | the engine's work stealing and preemption (`planner.rs`) |
| Per-network speed limits, schedules, data allowances | yes | not added |
| Torrents and Usenet over several networks | yes | not added (NetGuard's torrent engine is separate) |

**Neither project needs a server or Wintun.** Plexo's own README says it requires no VPN or virtual
network adapter, and NetGuard's binding is a socket option. A virtual adapter or a proxy would only be
needed to combine bandwidth for *any* program's traffic; MultiLink combines it for NetGuard's own
downloads.

## Licence report

- NetGuard: GPL-3.0-or-later, unchanged.
- Plexo: MIT, Copyright (c) 2026 Anmol Kapil (one `LICENSE` file at the repository root; the
  per-file headers were not individually inspected, as no file is reused).
- **No Plexo file was copied, translated or adapted.** Plexo is TypeScript/Electron, NetGuard is
  Rust, and the engine already had the machinery MultiLink uses. What was learned from Plexo is
  listed in `THIRD_PARTY_NOTICES.md`, with Plexo's MIT text. MIT code could be included in a GPL-3.0
  program; this has not been needed.
- Dependencies added: **none**. `reqwest`, `socket2` and `network-interface` were already the
  engine's.

## Files

New:

- `crates/engine/src/multilink.rs`: placement, per-adapter statistics, resting; unit tests.
- `crates/engine/tests/multilink.rs`: integration tests against the lab server.
- `crates/app/src/multilinkdlg.rs`: the MultiLink window; unit tests.
- `THIRD_PARTY_NOTICES.md`, `docs/multilink.md`.

Changed:

- `crates/engine/src/download.rs`: `Options::links`; the adapters built when a download starts
  (`link_set`); a connection's lease, the request and the received bytes through its adapter;
  failures and recovery; slow-connection shedding off with MultiLink; `Download::link_stats()`.
- `crates/engine/src/lib.rs`: `multilink` module, `LinkStat`.
- `crates/app/src/settings.rs`: `multilink`, `multilink_adapters`, `Settings::multilink_routes`;
  tests.
- `crates/app/src/app.rs`, `main.rs`: the menu item, the window, the options of each download.
- `ATTRIBUTION.md`, `CHANGELOG.md`.

Compatibility: no setting, identifier, path, native-messaging name, registry key or database
format was renamed. Two settings were added; an older settings file reads them as off.

## Known limitations

- **Real adapters can't be tested in CI.** The engine tests use loopback addresses (127.0.0.2,
  127.0.0.3) as stand-ins for adapters. They show that bound clients carry one download whole,
  that a failing adapter is left to the others, and that resume works. They don't show that two
  real adapters add speed.
- **Windows routing.** On Windows the engine binds an adapter's *address*. Windows then sends
  packets from that address through that adapter (the strong host model) unless it has been
  changed. Plexo additionally sets `IP_UNICAST_IF`, which pins the outgoing adapter even when the
  address alone would not. MultiLink does not add it: `reqwest` offers only an address, and
  pinning a socket before connecting needs a custom connector. If a second adapter stays idle
  while the other carries everything, Windows may be routing its traffic out of the other
  adapter; that is the case `IP_UNICAST_IF` would address, and the next thing to add.
- **IPv4.** On Windows a client binds one address, IPv4 when the adapter has one.
- **Windows Group Policy** *Minimize the number of simultaneous connections to the Internet* can
  turn Wi-Fi off while Ethernet is plugged in; set it to Disabled to keep both.
- **Slow-connection shedding is off for a MultiLink download.** The engine reconnects a connection
  far slower than the best one; adapters differ in speed on purpose, so it would do so forever.
  A dead adapter is still found by errors and timeouts.
- A phone tethered over USB needs its maker's driver to show up as an adapter.
- The first request (connection 1) goes through the first chosen adapter.
- Per-adapter figures are for the downloads running now, not a history.
- FTP, torrents, video pages and galleries are not combined: HTTP(S) downloads only.
- MultiLink works with HTTP/1.1 range requests. A server that refuses ranges, or limits each
  client's connections or total rate, limits what MultiLink can add.

## Build (Windows)

As the rest of NetGuard: Rust stable (`rust-toolchain.toml`, 1.95 or later) with the MSVC target.

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p mdm-engine
cargo test -p mdm-app
cargo build --release
```

The installer is built by the existing release workflow (`.github/workflows`); MultiLink changes
nothing in it.
