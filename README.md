<p align="center">
  <img src="docs/images/logo.png" alt="NetGuard Download Manager" width="128" height="128">
</p>

<h1 align="center">NetGuard Download Manager</h1>

<p align="center">
  A fast, free and open-source download manager for Windows, in a dark navy and emerald look.
</p>

<p align="center">
  <a href="https://github.com/ridoymd5924-debug/NetGuard-Download-Manager/releases"><img src="https://img.shields.io/github/v/release/ridoymd5924-debug/NetGuard-Download-Manager?label=release" alt="Latest release"></a>
  <a href="https://github.com/ridoymd5924-debug/NetGuard-Download-Manager/actions/workflows/ci.yml"><img src="https://github.com/ridoymd5924-debug/NetGuard-Download-Manager/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/ridoymd5924-debug/NetGuard-Download-Manager" alt="GPL-3.0 license"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-10B981" alt="Windows 10 and 11">
</p>

---

**NetGuard Download Manager** (short name: **NetGuard**) speeds up downloads by fetching a file in
several parts at once, resumes them after a crash or a dropped connection, catches downloads from
your browser, and downloads videos, galleries and torrents. It is laid out the way people who
know classic download managers expect, and it runs on Windows 10 and 11.

<p align="center">
  <img src="docs/images/main-window.png" alt="NetGuard Download Manager Main Window" width="850">
</p>

## Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/download-progress.png" alt="Multi-connection Download Progress" width="400"><br>
      <sub><b>Multi-Connection Progress & Server Info</b><br>Live segment tracking, server country & RTT, and automatic per-host connection caps.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/multilink.png" alt="NetGuard MultiLink" width="400"><br>
      <sub><b>NetGuard MultiLink</b><br>Combine multiple network adapters (e.g., Ethernet + Wi-Fi / USB tether) for a single download.</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/video-setup.png" alt="Video Downloader Setup" width="400"><br>
      <sub><b>Built-in Video Downloader</b><br>One-click yt-dlp & ffmpeg setup to grab videos up to 4K from YouTube and 1,000+ sites.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/themes.png" alt="Built-in and Custom Themes" width="280"><br>
      <sub><b>Built-in & Custom Themes</b><br>Switch between NetGuard, Classic, Native, High contrast, Metro, Adwaita, Breeze, Aero, Aqua, or load your own theme file.</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/extension-popup.png" alt="NetGuard Browser Extension Popup" width="280"><br>
      <sub><b>Browser Extension Popup</b><br>Catch browser downloads, toggle proxy/VPN routing, send to a remote server, and manage site exclusions.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/languages.png" alt="86 Languages Support" width="310"><br>
      <sub><b>86 Languages Included</b><br>Searchable language picker including Bangla, Arabic, and more out of the box.</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/video-button.png" alt="Browser Video Download Overlay Button" width="420"><br>
  <sub><b>Browser Integration Overlay</b> — Floating "Download video" button directly over web video players.</sub>
</p>

## Download

Go to the [**Releases** page](https://github.com/ridoymd5924-debug/NetGuard-Download-Manager/releases)
and pick the files of the newest release:

| File | What it is |
|---|---|
| `NetGuard-Download-Manager-<version>-setup.exe` | **The installer** (recommended). Installs for you only, or for everyone; sets up browser integration, `.torrent` and magnet links, and start with Windows if you ask. |
| `NetGuard-Download-Manager-<version>-portable.zip` | Unzip anywhere (a USB stick, say): the list and settings stay in its `data` folder, nothing is written to the registry. |
| `NetGuard-Download-Manager-<version>-x64.zip` | The same programs without an installer; settings in `%APPDATA%`. |
| `NetGuard-Download-Manager-<version>-extension-chromium.zip` | The browser extension for Chrome, Edge, Brave, Opera and Vivaldi (unzip, then **Load unpacked**). |
| `NetGuard-Download-Manager-<version>-extension-firefox.xpi` | The browser extension for Firefox (temporary add-on, `about:debugging`). |
| `SHA256SUMS.txt` | The checksums of every file above. |

**Install:** run the setup, follow the wizard. If Windows SmartScreen warns about an unsigned
program, choose **More info → Run anyway** (the releases are not code-signed yet).
**Requires:** Windows 10 or 11, 64-bit.

> This release has **no automatic updates**: NetGuard does not check for a newer version by
> itself. Download the new setup from the Releases page and run it over the old one.

## What it does

- **Speeds up every download** by fetching parts of the file at the same time, and keeps
  re-balancing until the last byte.
- **NetGuard MultiLink** combines multiple independent network adapters (such as Ethernet and
  Wi-Fi or USB tethering) to download resumable files simultaneously.
- **Resumes** after a crash, a restart or a dropped connection, without starting over.
- **Catches downloads from Firefox, Chrome, Edge, Brave, Opera and Vivaldi** through the browser
  extension, and gives them back to the browser when NetGuard isn't running.
- **Downloads videos** from web pages (a button appears over the video; playlists, subtitles,
  the sound alone), **image galleries** with gallery-dl, and **torrents and magnet links**
  (sequential order, RSS feeds, sharing limits).
- **Many links at once**: the Link grabber sorts them into packages and extracts archives
  (zip, 7z, rar). Debrid accounts (Real-Debrid, AllDebrid, Premiumize; experimental) download
  file-host links through your own account.
- **Downloads overnight** with queues and a scheduler that can wake the computer, then shuts it
  down if you like.
- **Through your VPN only**, if you want: hold every download to one network adapter, with a kill
  switch, and choose an encrypted DNS. Each download shows its server's country.
- **From your phone, or on a server**: control NetGuard from a phone on your home network
  ([how](docs/remote-control.md)).
- **Works from scripts too**: IDM-style command-line switches, a command-line tool, and a local
  API for other programs ([how](docs/command-line.md)).
- **Works with your AI assistant**: an MCP server lets Claude, Cursor or VS Code list, add, pause
  and remove your downloads ([set it up](docs/ai-assistants.md)).
- **Leaves you some speed**: limit one download or all of them, only while you're at the computer.
- **Dark Navy and Emerald by default**, with the original **Classic** look, **Native**, **High
  contrast** and the style themes (Metro, Adwaita, Breeze, Luna, Aero, Aqua) one click away in
  **View → Theme**, or your own theme in a text file ([how](docs/themes.md)). Everything larger,
  up to 200 %, with **View → Interface size**. 86 languages, and a portable version.
- **Works from the keyboard and with screen readers** (Narrator, NVDA)
  ([the keys](docs/keyboard-shortcuts.md)).
- **No ads, no trial, no account**. Free and open source.

Step by step: [your first download](docs/guide-first-download.md) ·
[catch every browser download](docs/guide-catch-browser-downloads.md) ·
[download overnight](docs/guide-download-overnight.md) ·
[download a video](docs/guide-video-from-page.md) · [all help pages](docs/README.md)

## Colours

The interface uses the NetGuard palette:

| Role | Colour |
|---|---|
| Background | `#0B1220` |
| Secondary background | `#111C2E` |
| Panel background | `#17243A` |
| Primary accent | `#10B981` |
| Secondary accent | `#059669` |
| Main text | `#F8FAFC` |
| Secondary text | `#94A3B8` |
| Borders | `#26354B` |

It is the built-in theme `crates/app/assets/themes/netguard.toml`; the layout and controls are
the classic ones.

## Build from source

Requires Windows, [Rust](https://rustup.rs) stable 1.95 or later (the MSVC toolchain), and
`git` (some dependencies come from Git repositories).