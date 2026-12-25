<p align="center">
  <img src="packaging/icons/youtfast.svg" width="96" height="96" alt="YouTFast icon">
</p>
<h1 align="center">YouTFast</h1>
<p align="center"><strong>A fast, native desktop client for YouTube.</strong></p>
<p align="center">
  <a href="https://github.com/bcosta19/youtfast/actions/workflows/ci.yml"><img src="https://github.com/bcosta19/youtfast/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/bcosta19/youtfast/releases/latest"><img src="https://img.shields.io/github/v/release/bcosta19/youtfast?sort=semver" alt="Latest release"></a>
  <a href="https://github.com/bcosta19/youtfast/releases"><img src="https://img.shields.io/github/downloads/bcosta19/youtfast/total" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="License: GPL-3.0-only"></a>
  <img src="https://img.shields.io/badge/rust-1.98%2B-orange?logo=rust" alt="Rust 1.98+">
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey" alt="Platforms: Linux, Windows, macOS">
</p>
<p align="center">
  <a href="https://github.com/bcosta19/youtfast/releases">Releases</a> ·
  <a href="https://youtfast.pages.dev/">Website</a> ·
  <a href="docs/user-guide.md">User guide</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>
<p align="center">
  <strong>English</strong> ·
  <a href="docs/i18n/pt-BR/README.md">Português (Brasil)</a> ·
  <a href="docs/i18n/es/README.md">Español</a> ·
  <a href="docs/i18n/fr/README.md">Français</a> ·
  <a href="docs/i18n/de/README.md">Deutsch</a> ·
  <a href="docs/i18n/it/README.md">Italiano</a>
</p>

Watch, search and keep your YouTube library in a native desktop app instead of
a browser tab. It uses a fraction of the memory and CPU of the website in an
Electron window ([measured below](#lighter-than-a-website-in-a-window)), with
hardware video decoding where supported. No browser engine, telemetry or
YouTFast-operated backend. Start signed out; accounts are optional. Built with
**Rust, egui and libmpv**.

<img src="assets/screenshots/watch.webp" alt="YouTFast playing Sprite Fright by Blender Studio, paused with chapters on the seek bar and Up next beside it">

<table>
  <tr>
    <td width="33%"><img src="assets/screenshots/theater.webp" alt="Theater mode playing Spring by Blender Studio"><br>Theater mode</td>
    <td width="33%"><img src="assets/screenshots/miniplayer.webp" alt="Search results with Spring playing in the mini player"><br>Mini player while browsing</td>
    <td width="33%"><img src="assets/screenshots/channel-light-pt-br.webp" alt="The Blender Studio channel page in the light theme, with the interface in Brazilian Portuguese"><br>Light theme, interface in Portuguese</td>
  </tr>
</table>

*Screenshots of YouTFast on Linux, signed out. The films are
[Spring](https://studio.blender.org/films/spring/) and
[Sprite Fright](https://studio.blender.org/films/sprite-fright/) by Blender
Studio ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)).*

## Quick install

Linux (x86_64): the Flatpak bundle, or the pacman package on Arch-based systems:

```sh
curl -fsSL https://youtfast.pages.dev/install.sh | sh
```

Windows 10/11, in PowerShell:

```powershell
irm https://youtfast.pages.dev/install.ps1 | iex
```

macOS 15+ on Apple Silicon, with Homebrew:

```sh
brew install --cask bcosta19/tap/youtfast
```

Each one checks the download's SHA-256. The setup `.exe`, ZIP archives and
every other route are under [Installation](#installation).

> [!NOTE]
> **YouTFast is young and still needs work.** It has a single maintainer and
> is in active `0.x` development: it already plays, searches and keeps a library,
> but expect rough edges and missing pieces. If something
> breaks or feels less polished than YouTube in the browser, that is a great
> place to help. See [how to contribute](#help-wanted).

## What you can do

| Feature | In YouTFast |
|---|---|
| Watch | In-window video, full screen, theater mode, audio-only mode and a compact mini player |
| Discover | Search filters, channel tabs, playlists, Shorts and paginated feeds |
| Stay in control | Captions, chapters, queue editing, configurable video buffer, keyboard shortcuts and desktop media controls |
| Keep a library | Device subscriptions, Watch later, history/resume, History sync and Google Takeout import |
| Read and explore | Descriptions, comments and attachments; optional transcripts and timeline previews |
| Make it yours | Six interface languages (EN, PT-BR, ES, FR, DE, IT), light/dark themes, palettes and native Linux Omarchy integration |

Optional accounts use the system credential store. Account ratings and playlist
edits affect the selected account; device subscriptions and device Watch later
stay local. [Read about accounts and stored data](docs/user-guide.md#your-library-with-or-without-an-account).

## Lighter than a website in a window

Many "YouTube desktop apps" are the website inside Electron. Measured on one
Linux desktop (median of 5 alternating runs) with the same search results
(`"blender open movie"`) and 1080p playback of *Spring*, full screen, signed out
([method, all runs, 0.7.0 comparison and caveats](docs/benchmarks.md)):

| | YouTFast 0.13.0 | Electron 44 + youtube.com |
|---|---:|---:|
| Search: memory (PSS, all processes) | **87 MiB** | 650 MiB |
| Search: CPU while idle | **0.0%** | 2.0% of a core |
| Playback (1080p): memory | **143 MiB** | 651 MiB |
| Playback (1080p): CPU | **5.2%** | 15.2% of a core |
| Processes | **1** | 8 |
| First window on screen | **0.11 s** | 0.30 s |
| On disk | **34 MB** (16 MB download) | 319 MB (304 MiB) runtime alone |

Numbers from other machines are welcome.

## Installation

**[Step-by-step install guide](docs/install.md)**, for each system:
Flatpak, Arch, Ubuntu/Debian, Fedora, Windows and macOS, with updating and
removing. Also on the website: <https://youtfast.pages.dev/install>.

Published versions are listed on GitHub Releases. A version bump in the
repository does not mean its packages have been published.
Packages are built and tested headlessly on GitHub-hosted runners; interactive
checks on clean Windows and macOS machines are still in progress. Download from
[GitHub Releases](https://github.com/bcosta19/youtfast/releases).

| Platform | Package | Requirements |
|---|---|---|
| Linux x86_64 | Flatpak bundle or `install.sh` | Flatpak, Freedesktop 25.08 runtime and desktop drivers/portals |
| Linux x86_64 | Native archive | glibc 2.39+, system libmpv 0.42+ with Lua and current yt-dlp/Deno; supports in-app updates |
| Windows x86_64 | Setup `.exe` (NSIS), `install.ps1` or portable ZIP | Current yt-dlp/Deno on PATH (setup `.exe` installs missing ones via winget); supports in-app updates; no publisher signature |
| macOS 15+ Apple Silicon | ZIP with app and dylibs | Current yt-dlp/Deno; supports in-app updates; ad-hoc signed, not notarized |
| Arch Linux x86_64 | Pacman package (`pacman -U` or `install.sh`) and source PKGBUILD | Built and installed in a clean Arch container by CI; AUR registration currently closed |

Native archives/bundles include an in-app updater in **Settings → About**
(SHA-256 verified against `checksums.txt`, with optional automatic minor/patch
updates and 1-click manual major updates). Release builds also generate
rendered Flathub, Winget and Homebrew Cask manifests (`channels.tar.gz`).
The Flatpak bundles its playback/extraction tools and targets compatible Linux
distributions at x86_64. It is not yet a Flathub listing or an app update remote.
The Arch recipe is not yet an AUR entry or an official pacman package.

[Platform details, checksums and limits](docs/distribution.md) ·
[Arch package maintenance](packaging/arch/README.md)

## Build from source

Install the compiler and system dependencies in
[CONTRIBUTING.md](CONTRIBUTING.md#getting-started), then run from the checkout:

```sh
cargo run --locked --release
cargo run --locked --release -- "https://youtu.be/dQw4w9WgXcQ"
cargo run --locked --release -- "rust egui"
```

Playback needs **libmpv 0.42 or newer with Lua support**, current yt-dlp and its
matching EJS/JS runtime. Older mpv versions can open stream URLs before they
become available, causing intermittent HTTP 403 failures. Optional browser-session
import also needs `python3` with the `yt_dlp` module. See the
[requirements](docs/user-guide.md#requirements).

**Cast to TV** plays videos on a Chromecast, a TV with Google Cast, or a smart TV
whose YouTube app supports DIAL, such as compatible Samsung TVs, and needs no
extra tool. Other TVs can be linked with the code their YouTube app shows. While
connected, YouTFast's player and the media keys steer the TV. See
[TV casting](docs/user-guide.md#cast-to-tv) for setup, supported targets and limits.

## Help wanted

YouTFast gets better with every bug report, test run and pull request, and you
do not need to know Rust to help:

- **Try it and tell us what breaks.** Especially on Windows and macOS, which
  have only been tested by CI so far. Steps to reproduce help the most.
- **Pick an issue.** Look for
  [good first issues](https://github.com/bcosta19/youtfast/labels/good%20first%20issue)
  and [help wanted](https://github.com/bcosta19/youtfast/labels/help%20wanted).
- **Translate.** English, Brazilian Portuguese, Spanish, French, German, and Italian exist; more languages are welcome.
- **Package it.** Winget, Homebrew tap and distribution packaging help is welcome.
- **Measure it.** Run the [benchmarks](docs/benchmarks.md) on your machine.

Start with [CONTRIBUTING.md](CONTRIBUTING.md); questions in issues are welcome.

## Guides and project status

| You want to… | Read |
|---|---|
| Learn controls, library, accounts and themes | [User guide](docs/user-guide.md) |
| Install, update or remove YouTFast | [Install guide](docs/install.md) |
| Choose a package or check platform coverage | [Distribution](docs/distribution.md) |
| See release contents and exclusions | [Changelog](CHANGELOG.md) |
| See work that is not implemented yet | [Roadmap](ROADMAP.md) |
| Report a bug or contribute | [Contributing](CONTRIBUTING.md) |
| Report a security issue privately | [Security policy](SECURITY.md) |
| Compare resource use | [Benchmarks](docs/benchmarks.md) |
| Prepare a release | [Release process](RELEASING.md) |

Library/settings stay on this device. Account cookies belong in the native
credential store, and local diagnostics redact private details. Account access
is unofficial and can trigger Google verification, sign-out or suspension.
Use the app signed out unless you deliberately choose that integration.
[Storage, privacy and account details](docs/user-guide.md#your-library-with-or-without-an-account).

## Related projects and acknowledgements

- [Spotifast](https://github.com/crmne/spotifast) — native Spotify client.
- [ZapFast](https://github.com/crmne/zapfast) — native WhatsApp client.
- [fastframe](https://github.com/crmne/fastframe) — shared foundations for native
  egui desktop applications.

YouTFast follows native desktop conventions from these projects and uses shared
egui/winit forks. Thanks also to [mpv](https://mpv.io),
[yt-dlp](https://github.com/yt-dlp/yt-dlp),
[egui](https://github.com/emilk/egui) and [Lucide](https://lucide.dev).
YouTFast's InnerTube client is developed in this repository; earlier releases
used [RustyPipe](https://codeberg.org/ThetaDev/rustypipe).

## License and disclaimer

[GPL-3.0-only](LICENSE). Dependencies retain their own licenses and notices;
see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

YouTFast is an unofficial client, unaffiliated with YouTube or Google. Using an
unofficial client may conflict with YouTube's terms of service. Use it at your
own risk.
