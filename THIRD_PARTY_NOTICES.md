# Third-party notices

NetGuard Download Manager is licensed under the GNU General Public License, version 3 or later
(see `LICENSE`); that does not change. Its origin and its bundled assets (icons, flags, the
IP-to-country database) are listed in [ATTRIBUTION.md](ATTRIBUTION.md). This file lists the
projects whose work informed a feature, and states exactly what was and was not taken from them.

## Plexo — reference for NetGuard MultiLink

- Project: **Plexo**, <https://github.com/anmolkapil/plexo>
- Licence: **MIT**, Copyright (c) 2026 Anmol Kapil (the `LICENSE` file of the repository that
  was studied; the full text is reproduced below).
- Used for: **NetGuard MultiLink** (Downloads → MultiLink), which downloads one file through
  several network adapters at the same time.

### What was reused

**No Plexo source code was copied, translated or adapted into NetGuard.** Plexo is an Electron
application written in TypeScript; NetGuard is Rust. NetGuard MultiLink is written for
NetGuard's own download engine (`crates/engine`, Mister Download Manager's, GPL-3.0-or-later),
which already had HTTP range requests, parallel segments and work stealing before MultiLink.

What was learned from Plexo's documentation and source, and written again in NetGuard's own
way:

| Idea | Where it is in NetGuard |
|---|---|
| A download's parts are fetched through each selected network, and a faster network takes more of them because streams draw from one shared queue of parts | `crates/engine/src/multilink.rs` (placement of connections), `crates/engine/src/planner.rs` (the existing shared segment list) |
| A socket must be tied to an adapter, not only given its source address, to be sure which adapter carries it (Plexo uses `IP_UNICAST_IF` on Windows, `SO_BINDTODEVICE` on Linux) | NetGuard already binds an adapter's address (Windows), its device (Linux) or its index (macOS): `crates/engine/src/net.rs`. `IP_UNICAST_IF` is **not** added by MultiLink (see `docs/multilink.md`, "Known limitations") |
| A network that keeps failing is left to the others and tried again later | `Links::failed` / `Links::lease` in `multilink.rs` |
| Combined bandwidth needs a separate internet line behind each network; two networks on one router add nothing | the note in the MultiLink window and in `docs/multilink.md` |

Because no Plexo file is incorporated, no Plexo copyright notice is attached to any NetGuard
source file. The MIT licence below is reproduced as the project's licence of the work studied,
and so that the acknowledgement is complete.

### Plexo's licence (MIT)

```text
MIT License

Copyright (c) 2026 Anmol Kapil

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Dependencies

NetGuard's Rust dependencies keep their own licences (see `Cargo.lock`). MultiLink adds none:
it uses `reqwest`, `socket2` and `network-interface`, which the engine already depended on.
