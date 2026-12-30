# Changelog

Notable user-facing changes are recorded here, following
[Keep a Changelog](https://keepachangelog.com/en/2.0.0/) and
[Semantic Versioning](https://semver.org/). A prepared entry is not proof that a
release has been published; the [GitHub releases](https://github.com/bcosta19/youtfast/releases)
are the distribution record.

## [Unreleased]

### Added

- Live chat beside a live stream or premiere on a tablet: next to the video, also in
  full screen, or under it when the tablet is upright. With channel emoji, badges,
  Super Chats, memberships and the pinned message, and a choice between top chat and
  all messages. It can be read, not written in.
- On a tablet the video follows the finger between its page, the corner and full
  screen, and goes on at the speed of the finger. Pages, menus, sheets, player
  controls and thumbnails enter and leave smoothly, and lists close the gap of a
  removed video.
- Cast to a Chromecast or a TV with Google Cast without installing anything. While
  connected, the player's own controls, the mini player and the media keys steer
  the TV, videos you open play there, and the TV goes on with the queue and
  autoplay by itself. Afterwards the video can go on here from the TV's position.
- Connecting to a TV with no video open here shows and steers what the TV plays,
  without changing it.
- Closing the mini player while casting stops the video on the TV, with **Undo**.
- Cast from the tablet interface: the button is in the top bar and the player.
- TVs linked with a code stay in the list until you forget them.
- Hold a finger on any text box and choose **Paste**.

### Fixed

- Live streams open at their live edge instead of at the oldest part that YouTube
  still has. The live button knows how far behind the stream plays, also after a
  pause, says so, and always leads back to the edge. Behind the edge there is a
  seek bar where a stream can be rewound.
- A live stream that stopped because the connection was lost starts again by
  itself, and one that has ended is no longer called live.
- No sound comes out of this device while it connects to a TV. Before, the video
  here played on until the TV had taken it, also one opened meanwhile. While a TV
  plays, nothing stays loaded here either.
- When a TV stops playing by itself, YouTFast says so.
- Waiting for the TV, or for an ad on it, no longer draws the page 30 times a second.
- The on-screen keyboard no longer closes as soon as a text box is tapped that ends
  up behind it, as in **Link a TV with a code**: the box moves into view instead.
- Locking the tablet no longer pauses a video: its sound goes on, without pictures, until
  it ends. Only a Short, which would begin again for ever, pauses. While locked, the queue,
  a playlist or the chosen list goes on, but no suggestion starts.
- A lock file left behind by an ended session no longer makes the app believe that
  the screen is locked.
- Videos published by several channels together show their channel again.
- Connecting to a TV no longer hangs on **Waiting for the TV…**. A TV that lists a
  YouTube app which is gone gets it opened again, one that is waking up or has a new
  address is waited for and looked for, and YouTube requests without an answer are
  made again on a new connection. The dialog says what it waits for, and after a
  failure offers **Retry**. While casting, a lost connection is made again and keeps
  the TV's video and position. Giving up and choosing a TV again starts at once.
- Locking the tablet no longer pauses the video on the TV while casting, and after a
  sleep the app asks the TV for its state and position at once.

### Changed

- TVs appear in the picker as they answer, once each, and the search starts when
  the picker opens.

### Removed

- The `catt` helper is no longer used.

## [0.14.0] - 2026-12-17

### Added

- Press F1 for shortcuts covering search, grid navigation, video tabs and playback.
  Drag tabs to reorder them or reopen the last closed video with Ctrl/Cmd+Shift+T.
- Find subscriptions, playlists and open tabs in the command palette. If nothing
  matches, Ctrl/Cmd+Enter explicitly searches YouTube.
- Hold Space for temporary 2× playback. Seek and mute in the mini player and
  picture-in-picture window, or use the wheel over volume controls or in full screen.

### Changed

- Adapt playback buffers to resolution and bitrate, shrink the buffers of paused
  inactive players and reclaim offscreen images and warm playback under memory
  pressure. Decode JPEG and PNG thumbnails off the interface thread, cancel
  obsolete queued downloads, including DeArrow thumbnails, and render directly
  to an unobstructed full-window video surface while the interface is idle.
- Public downloads (thumbnails, DeArrow, SponsorBlock, updates) use the same HTTP
  library as InnerTube, through clients kept separate from the signed-in one.
  Interface icons are rasterized at build time and the command line no longer
  needs an argument-parsing library, which removes `ureq`, `clap` and the
  runtime SVG renderer from release builds.
- Escape goes back while browsing with the mini player. Shift+Esc closes it.
- Clearing device history, the queue, hidden videos or saved channel speeds asks
  for confirmation. Video cards share actions across both menus.

### Fixed

- History sync options, history search and video tab shortcuts no longer fall
  back to English in German, Spanish, French and Italian.
- Long comment threads now keep a bounded number of row measurements in memory.
- Back (Alt+←, Cmd+[ on macOS, the mouse's back button) from a video opened on
  the watch page (a related video, the next or previous one, or autoplay) returns
  to the previous video in the same tab instead of the page underneath. Esc and
  the mini player still leave the watch page for the page it was opened from.

## [0.13.1] - 2026-12-09

### Changed

- The player uses less memory and does less work when video is offscreen,
  in audio-only mode or in an inactive tab. When you return to a paused
  video, its picture redraws without restarting playback.
- Playback now buffers up to 60 seconds ahead in Standard mode and 30
  seconds in Compact mode, subject to the existing memory limits. Skipping
  away from a video sooner can leave less unused data downloaded.

### Fixed

- **Delete file** and **Remove** keep the download in the list until all its
  files are deleted. **Clear finished** asks for confirmation and deletes the
  files of the selected finished downloads. A failed deletion stays available
  to retry.
- **Remove** keeps the account listed until the keyring confirms deletion.
  Removing the active account signs it out immediately, and new accounts
  keep their own keyring identities even after a failed sign-in.

### Security

- Updated `serde_json` to 1.0.157 for [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649)
  and [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650).
  YouTFast does not enable the `raw_value` feature the affected code needs.

## [0.13.0] - 2026-12-06

### Added

- **Video downloads** (off by default under **Settings → Downloads**, gated by a one-time notice): signed-out `yt-dlp` downloads (`--ignore-config`, never using account cookies) from the watch page (**Download** quality menu), video card context menu, command palette, and **Download all (N)** on playlists, **Watch later**, and channel **Videos** tabs (deduplicated, skipping live and upcoming streams, capped at 200 per batch with confirmation). Includes a backend queue (1–3 simultaneous downloads, 2–6 s start spacing, shared YouTube request-pause circuit, pause/resume/cancel/retry, restart resume, off-thread completion notifications), queue reordering (**Move up**, **Move down**, **Move to top**, and drag-and-drop on queued items), optional **Speed limit** (1/2/5/10 MB/s divided across simultaneous downloads), `ffmpeg` detection (falling back to **360p (single file)** and **Audio only** when missing), embedded chapters with `ffmpeg`, optional **Save subtitles** (embedded with `ffmpeg` or saved as sidecar `.vtt` files loaded during offline playback and deleted with **Delete file**), top-bar progress ring and popover, virtualized **Downloads** page, and offline local playback via `libmpv` with saved metadata and thumbnail fallback.
- **Multi-select in video lists**: **Select** toggle in video listings (search results, playlists, channel **Videos**, **Watch later**, **Liked**, **History**, **Home**, and **Subscriptions**) with card checkboxes, Shift+click range selection, `Ctrl+A`/`Cmd+A` select all, `Esc` exit, and a top selection bar for **Download** (when enabled, with 200-video confirmation), **Add to queue**, **Watch later**, and **Clear**.

### Changed

- **Video tabs** keep watch-page state (details, bounded comments and replies, SponsorBlock segments, scroll offset, exact playback position, pause state, audio-only mode and manual speed) across tab switches, hold up to two recently used inactive tabs warm in a bounded `K = 3` LRU pool with shrunk buffers and a five-minute idle timeout for instant switching, and reuse in-memory direct stream URLs (with automatic `yt-dlp` fallback) when returning to older cold tabs.
- **Large libraries** take less work to draw: Subscriptions, Watch later, History, channel **Videos** and the command palette spend less CPU time per frame and allocate far less. Subscription and Watch later checks no longer scan the whole library, the thumbnail cache no longer re-reads its folder to make room, and an idle device sync no longer rewrites the library file.

### Security

- Updated `rustix` to 1.1.6 for [RUSTSEC-2026-0486](https://rustsec.org/advisories/RUSTSEC-2026-0486). YouTFast does not call the affected extended-attribute functions.

## [0.12.0] - 2026-12-01

### Added

- **Device sync** marks each local address with a VPN or local network icon, hides known container and VM bridges, and lets you copy any displayed address with a click.
- **Local recommendations** on Home → **For you** now offer twelve clickable **Topics** chips that auto-apply alongside duration, channel discovery/familiarity, and ranking priority selectors, blending signed-out YouTube topic searches (forwarding duration and recency filters) with device watch history and interleaving them fairly while keeping custom interests and muted terms under a secondary collapsible section. Searching for custom interests when eligible watch history exists requires a separate opt-in.

### Changed

- The top bar shows YouTFast's own purple fast-forward emblem instead of a red play badge, and the app, website, README and package descriptions now name YouTFast as an independent, unofficial client for YouTube that is not affiliated with YouTube or Google. The website recommends using YouTFast signed out.
- **Local recommendations** space out YouTube lookups and reuse recent candidates in memory, so changing local ranking preferences uses cached candidates only. Retry and manual refresh can fetch missing candidates, including a previously failed date fallback. Slow sources no longer discard usable recommendations that have already loaded. Signed-in users can adjust the device fallback without reloading their account feed.

### Fixed

- Pause new YouTube requests after rate limits or bot checks instead of repeatedly retrying. The app shows the cooldown, and one deliberate request can check the connection after it ends.

### Security

- Updated the device-sync encryption library (`snow` 0.10.3, `curve25519-dalek` 5.1) for [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620). The affected AVX-512 code path needs a nightly compiler in the old version, so earlier release builds are not known to be affected.

## [0.11.0] - 2026-11-24

### Added

- **Device sync** finds your other computers by itself: with **Other device address** empty, YouTFast asks the local network which devices share the pairing key, asks the `tailscale` and `netbird` clients for their peers, and devices that synced share the other computers they know, so meeting any one computer is enough to meet them all. It syncs with every computer answering on the same **Listen port** with the same key, searching again every 10 minutes, when known devices stop answering, and on **Sync now**. Sync also starts at launch and a few seconds after its settings change, so a newly installed computer pulls the others' library as soon as the key is pasted. Local-network discovery needs incoming UDP on the listen port as well as TCP; the Flatpak cannot run the clients but still finds devices on the local network and through shared peers.

### Fixed

- `curl -fsSL https://youtfast.pages.dev/install.sh | sh` on Arch no longer quits silently at pacman's `Proceed with installation? [Y/n]`: the question now reads its answer from the terminal instead of the piped script, and without a terminal the installer asks for `--yes`.
- Marked members-only videos with a "Members only" badge on their thumbnails and on the watch page, instead of presenting them like any other video.
- Prevented a worker panic when parsing YouTube metadata or dates containing multibyte UTF-8 characters (such as `ç`).
- Reclaimed playback memory after resolution switches and closing video tabs instead of letting Linux RAM usage climb across repeated plays: tuned glibc's arena and mmap thresholds, trimmed freed heap pages on stop/unload, cleared mpv's cached yt-dlp JSON on stop, and deleted the video framebuffer plus flushed `vo_libmpv`'s internal video textures once playback confirms idle.

## [0.10.0] - 2026-11-22

### Added

- **Interface style** selector under **Settings → Appearance** with twelve selectable visual styles (**Cupertino Quiet** as the default, **Liquid Glass**, **Cinema Minimal**, **Warm Studio**, **Adwaita (GNOME)**, **Fluent Mica**, **Industrial (Braun)**, **Technical (Tiling)**, **Tactile Modern**, **Material Tonal**, **Paper**, and **Classic**), tailoring dark/light palettes, tonal surface elevation, hairline or sharp 1 px borders, tactile bevels, floating player dock, rounded miniplayer and pop-out PiP corners, sidebar width animation, and transition timing live while keeping custom JSON and Omarchy palettes intact.
- **Device sync** under **Settings → History**: optionally sync your device subscriptions, watch history (including resume positions), Watch later, device playlists, hidden videos, and blocked channels directly between your computers over Tailscale, NetBird, or a private local network using an encrypted connection authenticated by a shared pairing key, plus a **Sync devices now** command-palette action. Accounts, sessions, alert timestamps, and settings stay on each computer.
- Home → **For you** now offers persistent **Local recommendation settings**: duration, channel discovery or familiarity, interests, muted title terms, and priority for recent uploads or fewer views. Signed-in users can choose the local ranking instead of YouTube's. An optional first-run search sends up to three interests to YouTube without signing in when no eligible device history exists; muted terms stay on the device.
- Command palette (`Ctrl+K`, `Cmd+K` on macOS): a localized fuzzy list over sidebar views, page and player actions (`Refresh page`, `Toggle sidebar`, `Back`, `Forward`, `New video tab`, `Play` / `Pause`, `Mute` / `Unmute`, `Theater mode`, `Full screen`, `Mini player`, `Captions`, `Audio only`, `Transcript`, `Loop`, `Next video`, `Previous video`), Settings groups (`Appearance`, `Playback`, `Sidebar`, `History`, `Notifications`, `About`), recent searches, and recent watch history entries, navigated with `↑`/`↓`, `Enter`, `Esc` or the mouse without making network requests.
- Pop-out picture-in-picture OS window (`P` or the player/miniplayer control), with play/pause, close, and return-to-main-window controls alongside the existing in-window mini player. Always-on-top is requested where supported; on Wayland, use compositor rules for `youtfast-pip`.
- Optional DeArrow integration (both switches off by default under **Settings → Playback**): **Community titles (DeArrow)** sends only a 4-hex-digit SHA-256 prefix to `sponsor.ajay.app` and shows the original title on hover; **Community thumbnails (DeArrow — sends video ID)** sends the video ID to `dearrow-thumb.ajay.app` and keeps the YouTube thumbnail until the community image is ready. A winning vote for the original keeps YouTube branding. Turning thumbnails off cancels queued thumbnail requests; turning both options off also cancels queued title and thumbnail metadata lookups. DeArrow results are kept in memory, never saved to disk.
- Local device-only playlists stored in `library.json` (`local-` IDs, up to 200 playlists of 5,000 videos each), available in the **Playlists** sidebar entry both signed out and signed in (marked **On this device**), with create, rename, delete, reorder, **Play all**, and quick saving from the watch page's **Save** menu and video card menus.
- Playlist save menus scroll through all destinations, and device playlists explain when creation or adding videos is unavailable at capacity. **Play all** follows playlist order across regular videos and Shorts.
- Local feed filtering on Home and Subscriptions: **Not interested** and **Don't recommend channel** actions in card menus (excluding channel pages) hide individual videos (up to 5,000) and block channels (up to 1,000) on this device, excluding them from Home, Home's Shorts shelf, Subscriptions, and local recommendations (never from search results or channel pages); a persistent **Hide watched** chip toggles hiding watched videos on Home and Subscriptions; and **Settings → History** lists hidden video counts (**Clear**) and blocked channels (**Unblock**).
- Per-category SponsorBlock controls in **Settings → Playback** (`Sponsor`, `Self-promotion`, `Interaction reminder`, `Intro`, `Outro`, `Preview`, `Non-music section`, `Filler`), each configurable as **Skip automatically**, **Show skip button**, **Only mark on the seek bar**, or **Ignore**, with defaults preserving existing behavior. SponsorBlock requests now include `mute` segments, automatically muting playback inside `Skip automatically` mute segments and restoring audio on exit, stop, video change, or manual mute toggle; TV casting skips `Skip automatically` skip segments.
- Versioned JSON library backup and restore (**Settings → History → Back up library**: **Export library (JSON)** / **Import backup**, preserving device subscriptions, watch history with resume positions, and Watch later while leaving out accounts, sessions, and avatar URLs; also accepted by the Takeout picker) plus OPML 2.0 subscription export (**Export OPML**) for valid YouTube channel IDs. Exports cannot replace the app’s live library or settings files, and JSON exports must fit the restore limits.
- Remember playback speed globally across videos and restarts, with a **Remember for this channel** switch in the player's speed menu for per-channel overrides (channel speed takes precedence over global speed; temporary 2× hold-to-speed-up never overwrites stored speeds), plus **Settings → Playback → Per-channel playback speeds** to clear saved channel entries. Live streams stay at 1× at the live edge, while rewound live streams keep speed controls and 2× hold available to catch up and reset to 1× once back at the edge without overwriting saved speeds.

### Changed

- Refined recent and core UI components across styles: structured cards and compact remote controls in **Cast to TV**, status pill badges, styled monospace inputs and segmented interval selectors in **Device sync** and **Notifications**, colour-coded indented category rows in **SponsorBlock**, grouped category headers and keycap badges in the **Command palette**, styled inline playlist creation/rename inputs, and a distinct toggle chip for **Hide watched**.
- Stop submitting releases to the official Winget catalog; the maintainer has not accepted Microsoft's Contributor License Agreement. Windows setup and portable downloads, Homebrew updates and website deployment remain available.
- Playback progress saves no longer copy unchanged device playlists.

### Fixed

- Search can be submitted by clicking the magnifying glass in every interface style. The search hint and accent badges are more readable in built-in palettes.
- The floating playback dock adapts to narrow players without overlapping controls. Device-sync errors wrap, and Cast and sync status badges expose their text to assistive technology.

- The command palette blocks the mouse Back and Forward buttons while it is open.
- The command palette offers video full screen only on the watch page.
- Dismissing the command palette returns keyboard focus to the previous control when it is still available.
- Enter runs the highlighted command for the updated palette query, not the search behind it, and keeps an unmatched query editable.
- Tab and Shift+Tab move the command palette highlight forward and backward without leaving the search field.
- Keep account subscriptions pageable when all channels on the loaded pages are blocked.
- Keep hidden, blocked and filtered watched Shorts out of the Home shelf's Up next list.
- Apply channel blocks to signed-in Shorts when YouTube supplies an owner ID for the Short or another copy of it. Shorts without an identifiable owner can still be hidden individually.
- Rebuild local For you recommendations after hiding or restoring videos or channels, without requiring a manual refresh.
- Exclude hidden and blocked watches from the channel preferences used to rank local recommendations.
- SponsorBlock restores local audio even if its segment list refreshes during auto-mute.
- Unmuting or changing volume overrides SponsorBlock auto-mute for all overlapping segments.
- SponsorBlock mutes the full duration of a mute segment, including segments shorter than 300 ms.
- Changing a SponsorBlock category invalidates pending TV skip checks so they cannot seek using the old settings.
- On Windows, Google Cast now finds a `catt` installed with `pip install --user catt` or `pipx install catt`, even though those folders are not on the `PATH` a desktop application inherits; a running YouTFast picks it up at the next search.
- The TV picker no longer reports a missing `catt` as the search's error, which masked why no YouTube TVs were found: it is now guidance beside the results, and the IP-address and TV-code routes stay available without it.
- The **Cast to TV** picker no longer clips its TV-code section behind a too-short dialog: it now sizes to its full content in every language, and only scrolls when the screen is too short for it.

### Security

- Updated `url` to 2.5.9 to fix [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592).

## [0.9.1] - 2026-11-17

### Changed

- The Homebrew tap (`brew install --cask bcosta19/tap/youtfast`), the Winget manifests and the website now follow each release as soon as it is published, instead of being updated by hand; release notes on GitHub list the install commands and every asset's SHA-256.

### Fixed

- Playback now says when yt-dlp could not be started or could not get a video's streams, instead of "mpv could not recognize the stream format.", which mpv reported after opening the watch page itself.
- On Windows, the setup installer launches YouTFast with the `PATH` that includes the yt-dlp and Deno it just installed through winget, and tells the desktop to reload `PATH` for programs started afterwards.
- Videos play with libmpv older than 0.42 (Omarchy's stable mirror, Ubuntu, Debian, Fedora) instead of failing with "Could not play this video. The player did not identify the cause.": YouTube refuses a stream for a few seconds after handing it out, and YouTFast now retries it until it is available, so a video may start a few seconds late. libmpv 0.42+ still waits without retrying.

### Security

- Updated `rustls-webpki` to 0.103.17, which rejects certificate paths through the distrusted emSign intermediates (RUSTSEC-2026-0382), and `ctutils` to 0.4.8 (RUSTSEC-2026-0385). CI now fails on known advisories and on licences incompatible with GPL-3.0-only (`cargo deny`).

## [0.9.0] - 2026-11-16

### Added

- The README, user guide and installation guide in Brazilian Portuguese, Spanish, French, German and Italian, linked from a language switcher at the top of each.
- Installation-method-matched in-app updates: Arch Linux `pacman` updates via `pkexec pacman -U`, staged Windows setup and portable updates applied cleanly on exit/restart, sandboxed Flatpak update command copy, one-click **Restart now** actions, and periodic 12-hour background release checks.

### Fixed

- Fixed portable Windows updates to preserve unrelated DLLs, replace renamed executables without mixing old binaries with new dependencies, and conservatively retain files from legacy installs without a dependency manifest.
- Prevented self-updates from replacing mbx development-cache binaries and made Linux native updates verify an executable copy beside the install target before the atomic replacement.

## [0.8.1] - 2026-11-15

### Fixed

- Fixed release packaging on Windows when the system's default text encoding is not UTF-8.
- Added bundled monochrome fallback glyphs for Unicode 16/17 emoji when the platform's colour font lacks them, and preserved a comment link's original end when snapping its start around an emoji.
- Fixed characters that drew as empty boxes in comments, titles, descriptions and channel names on every platform: emoji from 2016 on (🤣, 🥹, 🫠, 🥳…), "small caps" and styled letters (ᴛʜɪs, 𝓗𝓮𝓵𝓵𝓸, ⓑⓤⓑⓑⓛⓔ), symbols and kaomoji (ʕ•ᴥ•ʔ, ᕕ( ᐛ )ᕗ, ༼ ◕_◕ ༽, ┻━┻). Emoji now show in colour in the platform's own style where it has a colour emoji font (Apple Color Emoji, Segoe UI Emoji, Noto Color Emoji), with skin tones, families and flags joined.
- Kept the text around a link or mention in a comment when YouTube's run boundaries fall inside an emoji, instead of dropping it.

## [0.8.0] - 2026-11-13

### Added

- Multi-column Subscriptions and channel search cards displaying channel handles, subscriber and video counts, verified badges, bio snippets, watch counts, clickable latest-video previews, and inline filtering and sorting (`Name`, `Recent`, `Most watched`), backed by in-memory InnerTube channel metadata enrichment.
- Inline live search filtering and `Play all` controls across Watch later and Liked videos, `Filter playlists` and visible video totals on Playlists, and scrollable `Load more` pagination inside History, Watch later, Liked videos, and Playlists.

### Changed

- Refined interface styling across cards, pill chips, hover actions, the top bar brand mark and search suggestions, integrated video tabs, player seek/volume controls, mini player backdrop, and built-in palette surface elevation.
- Framed the Home Shorts shelf with scroll and collapse controls and optional channel attribution on Shorts cards.
- Redesigned History with framed day sections, unified inline search (including account-only mode), and `{count} in progress` resume summaries; moved Watch later and Liked videos to responsive multi-column `video_card` grids; and gave Playlists stacked-tab grid cards.

### Fixed

- Fixed the 16:9-to-9:16 Shorts thumbnail crop to eliminate side bars and stretching, cleared Shorts card titles away from the `More` button, stopped highlighting card #0 before keyboard cursor navigation starts, and preserved horizontal wrapper spacing after `search_field` widgets.

## [0.7.0] - 2026-11-12

### Added

- Per-user Windows graphical NSIS setup installer
  (`youtfast-v0.7.0-x86_64-windows-setup.exe`) with Start Menu/Desktop
  shortcuts, Windows Uninstall entry, and optional `winget` installation of
  missing `yt-dlp` and `Deno`, alongside the portable ZIP.
- One-command verified installers served at `https://youtfast.pages.dev/install.sh`
  (Linux Flatpak, Arch `pacman -U`, and native `.tar.gz`) and
  `https://youtfast.pages.dev/install.ps1` (Windows), checking SHA-256 against
  `checksums.txt` before installing.

### Changed

- Redesigned the notifications popup and its empty state (#92).
- The top bar has a refresh button beside Back and Forward, and Refresh is
  now Ctrl/Cmd+R instead of plain `r` (#93).
- YouTube data, search and the signed-in account now go through an InnerTube
  client developed in this repository (`crates/youtfast-youtube/src/innertube/`)
  instead of the RustyPipe fork, which is no longer a dependency (#91). Session
  cookies stay in memory only: no client cache is written to disk any more.
  Playback extraction is unchanged and still uses yt-dlp through mpv.
- The response-format regression tests (`YT-1`…`YT-8`) now run the in-tree
  parsers directly, and `cargo test -p youtfast-youtube -- --ignored` checks
  the public endpoints live (search, RSS, channel tabs, watch page, comments).
  Unrecognised item renderers are logged so a YouTube layout change is visible
  instead of silently emptying a list.
- `packaging/channels.py` now renders multi-file `microsoft/winget-pkgs` 1.6.0
  manifests targeting the per-user NSIS setup installer, alongside the
  Homebrew Cask for a personal tap.

### Fixed

- Preserve comment reply/page continuation buttons, pinned-thread indicators,
  image attachments and voice-reply transcripts when reading InnerTube directly.
- Read spelled-out Shorts view counts correctly when only accessibility text
  is available, including thousand, million and billion multipliers.

## [0.6.2] - 2026-11-11

### Fixed

- Flatpak upgrades to mpv 0.42.0 and libplacebo 7.387.0 so playback waits for
  yt-dlp streams to become available instead of intermittently failing with
  HTTP 403 (#84). Native playback requires libmpv 0.42+ with Lua; Arch package
  dependencies and Windows/macOS bundle checks enforce the new baseline.
- macOS release packaging refreshes Homebrew metadata before installing mpv,
  so a hosted runner's stale formula cache cannot select an older playback stack.
- Remove a CI test that raced other font lookups while asserting the contents of
  a shared, single-entry cache; missing-font fallback remains covered by UI tests.

### Security

- The Flatpak mpv upgrade also includes the upstream playlist-entry validation
  fix for CVE-2026-123095.

## [0.6.1] - 2026-11-11

### Changed

- The Account page uses the Settings page's layout: a centered column of
  cards, with each account's and browser profile's buttons on its own row.

### Fixed

- Liked videos and Watch later load without retrying an incompatible
  playlist reader first (YT-8 in `docs/youtube-api-format.md`).
- A video that fails to open no longer leaves the previous video's picture on
  screen or draws the title and description inside the player: the player stays
  black with the error, and a spinner covers the wait for the first frame.
- The keyboard shortcuts window has roomier margins and sizes itself to its
  General and Player columns, leaving only the scrollbar's gutter on the
  right; short windows scroll the list instead of clipping it.
- Videos on a channel's page show their views, age and length again, and
  so do the same videos in Up next. YouTube changed how it lists a
  channel's own videos (YT-7 in `docs/youtube-api-format.md`).
- A channel's videos show the channel's avatar instead of its initial, and
  keep the channel's name on pages loaded with "Load more".

## [0.6.0] - 2026-11-09

### Added

- A step-by-step install guide for each system (Flatpak, Arch, Ubuntu and
  Debian, Fedora, Windows and macOS), with checking the download, updating
  and removing: `docs/install.md`, and an install page on the website in
  English and Portuguese.

- On Linux, Settings → Appearance → Interface font also lists the fonts
  installed on the computer, with a field to search them; the font chosen
  draws the whole interface. Windows and macOS keep System and Inter.

- The top-bar bell opens a scrollable notifications popup without leaving the
  current page; the sidebar still opens the full notifications page.

### Changed

- Settings no longer hug the left of a wide window: the page is centred, and
  a window with room for it lists the groups (Appearance, Playback, Sidebar…)
  in an index beside them. Clicking a group scrolls to it, and the index
  marks the group being read.
- Buttons, sidebar items and switches fade into their hover and pressed looks
  instead of changing in one frame. In Settings, a row with a switch takes
  the click anywhere on it, and a sidebar button moved up or down slides to
  its new place.

### Fixed

- The website's macOS steps now describe macOS 15's **Open Anyway** in
  Privacy & Security; right-clicking **Open** no longer opens an app that is
  not notarized.

## [0.5.2] - 2026-11-09

### Fixed

- Timestamps in comments and replies seek within the current video instead
  of reopening it, including timestamps at `0:00`.
- Timestamp and rich-text links respond across the visible text instead of
  requiring clicks below the letters; hover underlines use the same bounds.
- Enable the native browser integration so formatted web links in descriptions,
  comments and replies actually open in the default browser when left-clicked.
  The right-click Copy menu remains available.
- The watch page player now sizes to the video's actual aspect ratio (16:9,
  4:3, 21:9 and other landscape shapes) instead of leaving black bars inside
  a fixed pane; square and portrait videos keep YouTube's standard 16:9 box.
- The Up next column widens to take the remaining space, up to 600 px, with
  large thumbnails when the video is narrower than the column.
- Player sizing gives the picture the viewport space by keeping only the title
  and a 24 px bottom inset above the fold when the window is tall enough, and
  targets YouTube's minimum heights on short windows when the column allows.
- Theater mode uses the full content width for the video and keeps YouTube's
  113 px metadata strip below it, leaving room for the title and channel row
  above the fold; the metadata and Up next columns remain beneath it in a wide
  window.

## [0.5.1] - 2026-11-05

### Changed

- The source is now a Cargo workspace of focused crates under `crates/`
  (shared types, languages, player, appearance, storage, logic, YouTube, cast,
  desktop, backend, application and views), with the architecture described
  in `docs/ARCHITECTURE.md`. The application's behaviour, files and settings
  are unchanged.
- rustypipe is taken from YouTFast's published fork
  ([bcosta19/rustypipe](https://github.com/bcosta19/rustypipe), pinned by
  commit) instead of a copy in `vendor/rustypipe`, which removes about 37,000
  lines from the repository and the source archive.
- fastframe moves to v0.15.5, on the egui 0.36.2 fork shared with the sibling
  apps.

## [0.5.0] - 2026-10-30

### Added

- Session-only video tabs: open videos in the background using the context menu,
  middle-click or Ctrl/Cmd-click; switch with Ctrl+Tab / Ctrl+Shift+Tab and close
  with Ctrl/Cmd+W; the + button opens the next video in a new tab. Only the selected
  video plays; switching back resumes it where it was left, with the playlist or
  list it was playing from. Closing the last tab stops playback.
- Opt-in SponsorBlock remote skips for the video sent to a YouTube DIAL TV or
  Google Cast receiver. YouTFast checks TV telemetry independently of local
  playback and stops monitoring on disconnect; keep the app running. Subsequent
  TV autoplay videos and YouTube ads are not covered. Physical-device and native
  platform qualification remain pending.
- Native YouTube TV support through DIAL/Lounge, alongside Google Cast.
  Discovery combines SSDP and AirPlay announcements (used only to locate and
  verify a YouTube DIAL endpoint), with manual local-IP lookup for compatible
  Samsung TVs when multicast discovery is blocked. TV control identifiers
  remain in memory and do not use the YouTFast account session.
- Linking a TV with the code under YouTube's **Link with TV code**, for Apple TV,
  consoles and TVs on another network or behind guest-network isolation.
- TV sends join a YouTube app that is already open instead of closing it, work
  on TVs that do not let remotes close the app, and wait up to a minute for ads
  or the TV's account picker before reporting a failure. Idle TV connections
  renew themselves instead of asking to send the video again.
- TV discovery searches every private network interface and repeats the search,
  also checks Google Cast announcements for YouTube, and IP lookup asks the TV
  for its own endpoint (LG, Roku and others) before trying known ports. TVs with
  both paths keep separate connection choices, and known Google speakers are
  left out.
- Optional Google Cast TV picker and remote through `catt`: discover local
  devices, send the current YouTube video with its starting position, play,
  pause, skip ten seconds, adjust TV volume, stop or disconnect while leaving
  the TV playing. The local player pauses only after the TV confirms the
  requested video. `catt` must be installed separately; physical-device and
  native Windows/macOS qualification remain pending.

### Fixed

- Show channel avatars on Home's recommendations and on other lists in YouTube's
  newer card layout, instead of the channel's initial.
- Show local TV addresses in the picker to distinguish receivers with the same name.
- Keep both Google Cast and YouTube TV choices when a receiver advertises both,
  so either connection can be selected. Report failed native discovery when
  Google Cast finds no devices.
- Only use DIAL links marked as running instances when stopping a TV app.

## [0.4.0] - 2026-10-29

### Added

- Settings → Appearance → Interface font: YouTFast now draws with your
  desktop's own interface font by default (System), or with Inter as before.
  The choice applies at once and older settings start on System. When the
  system's font cannot be loaded, Inter draws instead, Settings says so and
  Report this opens a prefilled GitHub issue in your browser (nothing is sent
  by YouTFast). The player's time keeps fixed-width digits with either font.

- Settings → Sidebar lets you hide sidebar buttons and move them up or down,
  with Restore default. Account and Settings cannot be hidden. The number keys
  1 to 9 now follow the buttons as the sidebar shows them, so they shift when
  buttons are hidden or moved, and when Liked videos and Playlists appear on
  signing in.

- Website navigation transitions, section and FAQ reveals, and button feedback,
  respecting the system preference for reduced motion.

- Crawlable English and Portuguese website pages, application structured data,
  localized search/share descriptions and a sitemap for the Cloudflare Pages site.

- A bilingual project landing page with a local product demo, platform download
  links, Cloudflare Pages hosting and read-only website validation in CI.

### Changed

- The project landing page is rewritten in plain language: a download button that adapts to the visitor's system with direct release links and install steps, six feature cards, a "How it works" section for developers, a readable benchmark and a longer FAQ. Fonts are now compact WOFF2 subsets.

- The project landing page uses the Cinema design with bundled Noto Sans,
  light/dark/system themes and more space around the frequently asked questions.

- Audio-only mode has its own headphones button in the player controls, with the
  accent line under it while the mode is on, instead of a row inside the Quality
  menu.

### Fixed

- Scrolling is smoother and uses less CPU on History (long histories are only
  drawn where they show and are no longer re-sorted on every frame), Home,
  Notifications and the comments under a video, and audio-only playback no
  longer redraws the window for every tick of the seek bar.

- Keyboard focus is visible on navigation, buttons, chips, rows and switches;
  player and miniplayer controls can be reached while a video is playing.
- A double-click on video no longer also pauses it. Back and forward leave the
  player untouched when there is no page to navigate to.
- Account names can be edited before saving, and channel tabs and search remain
  usable in narrow windows.
- Account sessions can be retried after temporary network or keyring failures;
  browser profile discovery now follows Windows and macOS locations as well.
  Timed-out credential writes attempt to restore the previous entry.
- Account rating and playlist changes wait for confirmation before accepting
  another change to the same item; slow writes no longer hold up unrelated loads.
- The next-video countdown follows queue edits, disabling SponsorBlock discards
  late segments, and editing a search clears suggestions for the previous text.
- Takeout subscriptions with quoted, multiline channel names now import correctly.
- The project website keeps its navigation and theme/language controls within
  narrow screens, uses larger controls, translates the footer navigation label,
  and clarifies that platform links open the release packages page.
- Search, feeds and the account work on a freshly installed Windows. YouTube's
  certificates are now checked by the operating system, which downloads the
  root certificates it does not have yet; before, every request failed until
  another program (a browser) had made Windows fetch Google's root. A
  certificate that still cannot be verified is reported as such instead of a
  generic request failure.
- Without OpenGL 2.0 (an outdated graphics driver, or a virtual machine without
  3D acceleration) YouTFast now explains why its window cannot open instead of
  closing silently.
- The Windows executable carries the YouTFast icon, so Explorer, shortcuts, the
  Start menu and the taskbar no longer show a generic one. The macOS bundle has
  its icon too, for Finder, Launchpad and the Dock before launch.
- In Settings, the Video buffer and History sync descriptions no longer run
  underneath their menus: the row leaves room for the widest choice in every
  interface language.

## [0.3.0] - 2026-10-24

### Added

- About section and built-in updater in Settings → About (`src/desktop/updater.rs`):
  shows the installed version and bundled changelog, checks GitHub Releases for new
  versions with optional system desktop notifications, supports automatic SHA-256-verified
  updates for minor (`0.x.0`) and patch (`0.0.x`) releases with changelog notes of what
  changed, and requires manual confirmation via the in-app Update button for major
  (`x.0.0`) releases.
- Distribution channel manifest generator (`packaging/channels.py`): produces a
  Flathub source-build manifest (`io.github.bcosta19.YouTFast.json`), a Windows
  Winget singleton manifest (`bcosta19.YouTFast.yaml`), and a macOS Homebrew
  Cask (`youtfast.rb`) with exact release asset SHA-256 digests.
- Configurable video buffer in Settings → Playback (`PlaybackBuffer`): defaults
  to mpv's standard 150 MiB ahead / 50 MiB behind for smoother playback on
  unstable connections and faster seeking, with a compact 50 MiB / 20 MiB option
  for lower RAM and data usage.
- Audio-only mode: stream and decode only the audio track (`ba/b` and `vid=no`)
  for the current video, reducing bandwidth and CPU/GPU usage during background
  listening. Accessible via the player Quality menu or `Shift+A`. Resets to
  standard video when opening another video or restarting the app.
- History sync settings: keep account and device history separate, merge them
  in YouTFast with local resume positions, or also send started playback to the
  signed-in account's YouTube history. Merged history has All, Account and This
  device filters; removing an entry only changes this device.

### Fixed

- The miniplayer is now a compact frameless video box with rounded corners,
  without an outer window title bar or bottom metadata bar.
- `↑` and `↓` outside the player now scroll the active page vertically instead
  of stepping sideways through grid selections; `j` and `k` keep item cursor
  navigation.
- Page scrolling now uses `fastframe-scroll`: mouse wheel notches scroll 120
  points instead of egui's 40-point default, and Linux touchpad gestures are
  scaled with momentum glide and axis locking.
- History row controls stay aligned; selected text, helper text and counts
  have readable contrast, and letter avatars remain visible on selected rows.
- Channel banners crop without stretching, back/forward use matching arrows,
  and watched thumbnails show only the played portion of their progress bar.
- The sidebar toggle (`b`, or the top bar's button) overrides the automatic
  rail on watch and narrow layouts on its first press. Its choice then rules
  every page for that run; the collapsed preference continues to be saved.
- Scrolling a channel page works from anywhere on the view (including over
  the banner, header, tab bar, and chips), scrolling the whole page rather
  than restricting scroll interaction to the video grid box.

## [0.2.0] - 2026-10-22

### Added

- Spanish, French, German and Italian interface languages, chosen in
  Settings alongside English and Brazilian Portuguese.
- Optional miniplayer while scrolling to the watch page's comments, enabled
  in Playback settings. Returning from it reveals the inline video again.
- Opening or pasting a channel link (`/@handle`, `/channel/UC…`, `/c/name`,
  `/user/name`) opens the channel page instead of searching for the URL.

### Changed

- The window opens without waiting for the installed fonts that draw the
  scripts Inter lacks; they are found meanwhile and put in once ready. After a
  while without opening the app, its first frame came 1.5 s sooner on the
  benchmark machine ([docs/benchmarks.md](docs/benchmarks.md#startup)).
- Thumbnails already on disk show at once instead of waiting behind the
  page's downloads, and downloads keep their connections open.
- The player no longer loads mpv's own interface scripts (statistics,
  console, menus, command palette), which YouTFast never shows: six fewer
  threads and a little less memory from the start.

### Fixed

- Switching to About while a channel link is loading keeps the channel's
  resolved identity, header and Subscribe button.
- Scrolling a playing video keeps its aspect ratio and clips it below the
  toolbar instead of drawing over the search field.
- A network failure while fetching YouTube's visitor data, which the first
  requests of a session do, no longer closes the app: the page shows the
  error and can be retried.
- A listing whose loading hangs now shows, after a minute, an error that can
  be retried instead of loading forever. The subscriptions feed keeps no time
  limit, since many channels take long.
- Sorting a channel's videos, Shorts or live streams by Latest, Popular or
  Oldest works again: YouTube had started refusing the request.
- A channel's Shorts tab lists its Shorts again instead of showing none.
- A channel's Playlists tab lists its playlists and podcasts again instead of
  showing none.
- A channel's header shows its real subscriber and video counts: it showed
  the video count as subscribers, and "2.2K videos" as 22.

## [0.1.0] - 2026-10-17

First release, published as a pre-release for Linux x86_64, Windows x86_64 and
macOS Apple Silicon. Interactive Windows/macOS qualification is still pending.

### Added

- Native libmpv playback, hardware decoding where available, full screen,
  theater mode, movable mini player, keyboard and desktop media controls.
- Search for videos, channels and playlists; filters, channel tabs, paginated
  feeds/playlists, queue editing, Shorts and browser-style navigation.
- Captions, chapters, comments and image/GIF attachments; optional transcripts,
  timeline previews and SponsorBlock integration.
- Device subscriptions, Watch later, history/resume, bounded Takeout imports
  and new-upload notifications.
- Optional named accounts through the system credential store; account ratings
  and playlist edits, with rollback when YouTube refuses a write.
- English and Brazilian Portuguese, immediate language switching, light/dark
  themes, shared palettes and Omarchy integration for native Linux installs.
- Offline demo fixtures and bounded, redacted local diagnostic logs.
- Release documentation, source archives with locked Rust dependencies,
  checksums, Linux/Flatpak packaging, Windows/macOS candidate/source bundling
  and a clean Arch package build with an AUR recipe.

### Fixed

- Account switching/expiration rejects stale private responses and dismisses
  account menus; writes remain attached to their originating session.
- Corrupt or unreadable local data is preserved; exit saves cannot be replaced
  by older snapshots, and imports cannot overwrite newer local edits.
- Bounded shared thumbnail downloads, retry/backoff and attachment decoding
  reduce duplicate requests and uncontrolled memory use.
- Playback failures report controlled error categories; external diagnostics
  and dependency logs cannot expose account/session data.
- Clipboard actions, scrolling/selection and newer YouTube playlist layouts.

### Not included in 0.1.0

- Flathub/AUR publication, a signed pacman repository, and automatic app updates.
- Linux ARM64, macOS Intel/universal binaries, AppImage, DEB/RPM, Windows MSI/MSIX
  and a macOS DMG installer.
- Windows publisher signing and macOS Developer ID signing/notarization.
- Live chat, downloads and an official Google OAuth sign-in flow.
- Account/browser access from inside Flatpak beyond its explicit portal/keyring
  permissions. Browser profiles remain outside the sandbox.

These exclusions are scope decisions, not completed features promised for a
specific next version. See [ROADMAP.md](ROADMAP.md) for follow-up gates.

[Unreleased]: https://github.com/bcosta19/youtfast/compare/v0.14.0...HEAD
[0.14.0]: https://github.com/bcosta19/youtfast/compare/v0.13.1...v0.14.0
[0.13.1]: https://github.com/bcosta19/youtfast/compare/v0.13.0...v0.13.1
[0.13.0]: https://github.com/bcosta19/youtfast/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/bcosta19/youtfast/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/bcosta19/youtfast/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/bcosta19/youtfast/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/bcosta19/youtfast/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/bcosta19/youtfast/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/bcosta19/youtfast/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/bcosta19/youtfast/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/bcosta19/youtfast/compare/v0.6.2...v0.7.0
[0.6.2]: https://github.com/bcosta19/youtfast/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/bcosta19/youtfast/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/bcosta19/youtfast/compare/v0.5.2...v0.6.0
[0.5.2]: https://github.com/bcosta19/youtfast/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/bcosta19/youtfast/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/bcosta19/youtfast/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/bcosta19/youtfast/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/bcosta19/youtfast/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/bcosta19/youtfast/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/bcosta19/youtfast/releases/tag/v0.1.0
