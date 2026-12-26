# YouTFast user guide

[Back to the overview](../README.md) · [Install YouTFast](install.md) · [Platform details](distribution.md)

**English** · [Português (Brasil)](i18n/pt-BR/user-guide.md) · [Español](i18n/es/user-guide.md) ·
[Français](i18n/fr/user-guide.md) · [Deutsch](i18n/de/user-guide.md) · [Italiano](i18n/it/user-guide.md)

## Requirements

| What | Why | Arch | Debian/Ubuntu |
|---|---|---|---|
| libmpv 0.42+ | Playback, linked at build time | `mpv>=0.42.0` | `libmpv-dev` (check version) |
| yt-dlp | The streams mpv plays and playback retries | `yt-dlp` | `yt-dlp` (keep it current) |
| Deno / matching yt-dlp EJS | YouTube extraction challenges | `deno` and distribution EJS package | See [yt-dlp setup](https://github.com/yt-dlp/yt-dlp/wiki/EJS) |
| Rust 1.98 | Pinned in `rust-toolchain.toml` | `rustup` | `rustup` |
| python-secretstorage | Optional: signing in with a Chromium-based browser's login | `python-secretstorage` | `python3-secretstorage` |

mpv 0.42 or newer must be built with Lua (the usual packages are): it resolves
YouTube links through its `ytdl_hook` script and waits until yt-dlp's streams
become available. Older hooks can open them too early and receive HTTP 403.
Keep yt-dlp and its JS runtime on `PATH`. Check the installed **libmpv package**
version, not its client API version or a separately installed mpv executable.
If your distribution only provides older libmpv, upgrade from a trusted source
or use a Flatpak release containing mpv 0.42+.
Browser import also needs `python3` with the `yt_dlp` module; an executable-only
yt-dlp install does not supply that Python module.

## Running

```sh
cargo run --locked --release
cargo run --locked --release -- "https://youtu.be/dQw4w9WgXcQ"   # open a link
cargo run --locked --release -- "rust egui"                      # or search
```

| Key | Action |
|---|---|
| Space, K | Play or pause |
| ←, → | Back or forward 5 s |
| J, L | Back or forward 10 s |
| Ctrl+← / → (Option on macOS) | Previous / next chapter |
| Home, End; 0–9 | Beginning / end; position in tens of percent |
| ↑, ↓; M | Scroll page vertically outside the player; volume ±5% inside the player; mute (Shorts use ↑/↓ for videos) |
| C; <, >; comma, period | Captions; speed; previous / next paused frame |
| Shift+N, Shift+P | Next / previous in the playback source |
| I; P; T; Shift+A | Mini player; picture-in-picture window; theater mode; audio-only mode |
| F, double click | Full screen |
| Ctrl/Cmd+K | Command palette (views, player/page actions, Settings groups, recent searches and recent history) |
| /; ? | Focus search; open shortcut help |
| Alt+← / →; mouse back / forward | Browse back / forward (Alt keys on Linux/Windows) |
| Ctrl/Cmd+R | Refresh the current page |
| Esc | Dismiss a menu/help/countdown, leave full screen, leave the watch page, or go back |
| Ctrl/Cmd+L, Ctrl/Cmd+F, Tab, F1 | Select search text, focus a visible filter, fill the highlighted suggestion, show shortcuts |
| Cmd+[ / Cmd+] | Back / forward on macOS |
| PageUp / PageDown, Home / End | Scroll by page, jump to the edges on pages without a list or player |
| Ctrl/Cmd+T, Ctrl/Cmd+Shift+T, Ctrl/Cmd+1–9, Ctrl/Cmd+W | New tab, reopen last video, select by number, close |
| J / K, ← / → | Grid rows and columns. H/L switch channel tabs or move horizontally in other grids |
| Ctrl/Cmd+Enter, Q, W, X | On a video cursor, open a tab, enqueue, toggle Watch later, select |
| S, =, Enter, Shift+Esc | Skip offered segment, reset speed, play now during countdown, close mini player |

The palette also finds channels, tabs and local playlists. With no match, use Ctrl/Cmd+Enter to search YouTube explicitly. Drag tabs to reorder them or right-click for options. Reopening restores only the video in the same account session, using normal resume rules.

Hold Space during playback for temporary 2×. Use the wheel over volume controls or in full screen. In PiP, use M, arrows, J/L, P to return or Esc to close. In Cast, Enter submits the focused field and Esc closes the picker. Clearing history, the queue, hidden videos or channel speeds requires confirmation.

Text inputs and menus keep their own keys. Focused buttons own Space, and a
focused volume slider keeps its arrow keys. Outside the player, ↑/↓ scroll the
active page vertically and J/K move item selection (`g`/`G` jump to the top or
bottom). Hold the video to temporarily play at 2×; releasing restores the
previous speed without changing the saved speed. Playback speed chosen via
`<`/`>` or the player's **Playback speed** menu is remembered across videos and
restarts; toggle **Remember for this channel** in that menu to save a speed for
the current channel instead (channel speed takes precedence over the global
speed, up to 500 channels, and can be cleared under **Settings → Playback →
Per-channel playback speeds**). Live streams stay at 1× at the live edge; if a
live stream is rewound behind the edge, speed controls and 2× hold remain
available to catch up and reset to 1× once back at the edge, without
overwriting saved speeds. The player menu also offers repeat, caption
size/background, copying a timestamped link, and opening the video in a browser.

Search uses YouTube's InnerTube interface directly, with separate video,
channel and playlist results. Video filters include date, duration, live status and ordering.
Back/forward restores the page, query, filters, selection and scroll position.
Each video opened from the watch page (a related video, the next or previous
one, or autoplay) is a page of its own: Back returns to the previous video, in
the same tab. Esc and the mini player leave the watch page for the page it was
opened from.
Cards have channel links, a menu and quick Watch later/queue actions. The queue
can be reordered or trimmed; the mini player is a compact frameless 16:9 video
box in the bottom-right corner (click to return to the watch page, or hover for
play/pause and close controls), and the pop-out picture-in-picture window (`P`
or the player control) opens a separate window with play/pause, close, and
**Return video to main window** controls. That action moves playback back
without pausing; if the main window stays minimized, restore it manually.
On Wayland, the app cannot keep PiP above other windows or raise or restore
the main window. If your compositor supports window rules, match the PiP app
ID `youtfast-pip` to keep it above other windows. Playlist playback continues
beyond the initially loaded page. Device history supports filtering and
removing individual entries.

In a wide window, Settings lists its groups in an index beside them: click a
group to scroll to it. A row with a switch can be clicked anywhere, not only
on the switch.

Settings → Sidebar chooses which sidebar buttons are shown and their order
(switch to hide, arrows to move, Restore default to undo). Account and Settings
cannot be hidden. Liked videos still appears only when signed in; Playlists is
available both signed out (showing device playlists) and signed in.
The number keys 1 to 9 open the buttons as the sidebar shows them.

Settings → Playback → Miniplayer while scrolling keeps a video visible in the
corner miniplayer when you scroll past it to read comments. It is off by default.
Scrolling back reveals the inline player again; clicking the miniplayer returns
to the video at the top of the page. Closing the miniplayer pauses playback.

Settings → Playback → **Community titles (DeArrow)** and **Community thumbnails
(DeArrow — sends video ID)** are off by default. Community titles query
`sponsor.ajay.app` using only a four-hex-digit SHA-256 prefix of the video ID
and show the original YouTube title when hovering a replaced title. Community
thumbnails send each video's ID directly to `dearrow-thumb.ajay.app` and fall
back to YouTube's thumbnail when unavailable. All DeArrow responses and
thumbnails stay in a bounded in-memory cache only and are never saved to disk.

Settings → Playback → Video buffer chooses between two demuxer cache budgets:
**Large — up to 60s (150 / 50 MiB)** (the default, buffering up to 60 seconds
ahead for unstable connections and quick nearby seeks) and **Small — up to 30s
(50 / 20 MiB)** (for lower RAM and data usage when skipping videos early).
These are ceilings. The player adjusts the buffer to the resolution and bitrate,
and returns to the selected limits for a minute whenever playback stalls. Up to
two inactive videos stay loaded for five minutes. Low memory releases them
sooner, along with offscreen thumbnails; switching back to a released video
takes longer.
Audio-only mode (`Shift+A` or the headphones button in the player's controls)
streams and decodes
only the audio track (`ba/b` and `vid=no`) for the current video, resetting to
standard video when opening another video or restarting the app.

Settings → Playback → **Skip sponsors (SponsorBlock)** is off by default and queries
SponsorBlock (`sponsor.ajay.app`) using only the first four hex digits of the video
ID's SHA-256 hash. When enabled, choose a behavior for each of the eight categories
(**Sponsor**, **Self-promotion**, **Interaction reminder**, **Intro**, **Outro**,
**Preview**, **Non-music section**, **Filler**): **Skip automatically** (default for
sponsors, self-promotion, and interaction reminders), **Show skip button** (default for
the remaining categories), **Only mark on the seek bar**, or **Ignore**. Mute-action
segments in categories set to **Skip automatically** automatically mute playback while
inside the segment (when not already muted) and unmute upon leaving, stopping, opening
another video, or manually toggling mute.

The watch page also shows the description (timestamps seek), chapters
and comments, loaded through InnerTube. Comments and replies also display
image and animated GIF/WebP attachments. Attachments use the bounded thumbnail
cache, decode in the background and animate only while visible.
Channel pages have tabs — videos,
shorts, live, playlists and about — and a search of the channel's own
videos.

Channel pages include a banner and video ordering. Playlists show their cover,
metadata and the currently playing item. Shorts use a portrait stage with
next/previous controls and wheel navigation. Members-only videos show a
**Members only** badge on regular video thumbnails (a gold star on compact
thumbnails) and under the title on the watch page when YouTube supplies the
badge; Shorts cards and the Shorts shelf do not show it. The interface starts in English.
Choose English, Português (Brasil), Español, Français, Deutsch or Italiano under
Settings → Appearance → Language; the change applies immediately and is kept
between runs, including for desktop notifications. Older settings also default
to English. Video titles, comments, and caption preferences keep their own
languages.

The watch page can show a searchable, synchronized transcript and timeline
thumbnail previews when YouTube supplies the required public metadata. These
optional requests start on demand, run without an account, and use bounded
downloads. Missing captions/storyboards or an upstream restriction may leave
the feature unavailable; playback remains through libmpv.

For synthetic UI previews, build with `--features demo` and run:

```sh
cargo run --locked --features demo -- --demo --demo-view watch --demo-size 1280x800
cargo run --locked --features demo -- --demo --demo-view home --demo-light
cargo run --locked --features demo -- --demo --demo-view settings --demo-language pt-BR
cargo run --locked --features demo -- --demo --demo-view theater --demo-maximized
```

Demo mode opens an isolated window without accounts, user files, network,
playback or desktop media registration. It renders fixture states, not every
backend interaction. `--demo-capture target/example.png` captures that window
and closes it. `--demo-maximized` starts the preview maximized. In the watch
view, `--demo-aspect 4:3` (also `16:9` or `21:9`) stretches the synthetic
artwork to another shape; `9:16` uses the portrait fallback. The `watch`,
`theater` and `fullscreen` views show those layouts. The playback bindings follow
[YouTube's published shortcuts](https://support.google.com/youtube/answer/7631406),
with the list and Shorts adaptations described above.

The desktop's media keys and panels (MPRIS, so `playerctl` works too)
control playback, and a second launch hands a link or search to the
window already open instead of opening another.

## Cast to TV

YouTFast plays videos in the YouTube app of a TV, as a phone does with a
Chromecast. The TV streams the video itself; YouTFast is its remote. No extra
tool is needed. There are three ways to reach a TV:

- **Google Cast**: Chromecast, Google TV Streamer and TVs with Cast built in.
- **DIAL**: Samsung, LG, Roku, Fire TV and other TVs that expose their YouTube
  app on the network. A TV that offers both is listed once.
- **TV code**: any device whose YouTube app shows **Link with TV code** (Apple
  TV, game consoles, a TV on another network).

1. Turn on the TV and connect it to the same local network. Guest-network
   isolation and blocked multicast can prevent discovery; the search is sent on
   every private network interface, so VPNs and container bridges do not hide
   the TV's network. A firewall can drop the TVs' replies to a network-wide
   search: on Windows, allow YouTFast when Windows asks, or use the IP or
   TV-code options below. Only private and link-local addresses are accepted.
   Google Cast uses port 8009; DIAL uses the endpoint advertised by the TV.
2. Click **Cast to TV** in the player or the top bar. The search starts when the
   picker opens and TVs appear as they answer; there is no background network
   scan, and no app is launched by a search.
   If a TV is missing, enter its IP under **Find a TV by IP address** and press
   **Find TV**.
   To link with a code, open YouTube on the TV, then **Settings → Link with TV
   code**, type the 12-digit code under **Link a TV with a code** and press
   **Link TV**. The code is used once. The linked TV stays in the list until you
   forget it with the cross beside its name; its name and screen identifier are
   kept in the settings file on this device.
3. Choose the TV. The open video goes on there from the same position, a live one
   at its edge. This device is silent from the moment you choose a TV. With no video open,
   or only a paused one in the mini player, YouTFast changes nothing on the TV: it
   does not even open YouTube there. It takes over what the TV plays, with
   position, pause and volume, follows it, and steers it from here. The next video
   you open plays on the TV. If the TV shows an ad or asks
   who is watching, answer on the TV; YouTFast never handles that login.
   YouTFast says what it is waiting for: the TV, its YouTube app or YouTube's
   servers. A TV that does not answer is given up after about 15 seconds, one
   that is still opening YouTube after 30, with the reason and **Retry**, which
   connects from the beginning. **Cancel** gives up at once. If the TV does not
   start, the video goes on here as before, unless the screen was locked meanwhile.
4. While connected, the player shows **Playing on** and the TV's name. Its play,
   pause, seek bar, chapters, volume and mute, the mini player, the shortcuts and
   the media keys all steer the TV. Every video you open, and next and previous,
   play on the TV. The queue and, with autoplay, the next videos are sent along,
   so the TV goes on by itself, also when this device sleeps; YouTFast follows it
   to the next video. Speed, captions, quality and audio only belong to the
   player here and do not change the TV.
5. Open **Cast to TV** again for the remote: play, pause, ten seconds back or
   forward, and volume. **Stop on TV** ends the video there and closes the
   YouTube app where the TV allows it. **Disconnect; keep TV playing** leaves the
   TV alone. Either way the player here takes over the TV's position, paused. It
   does the same, with a message, when the TV stops playing by itself.
   Closing the mini player, by its button or with a swipe, stops the video on the
   TV too and leaves the TV; **Undo** plays it there again from the same position.
   A video that did not come from this device keeps playing on the TV, and the
   message offers **Stop on TV** instead.
   Quitting YouTFast leaves the TV playing. If this device loses its network, it
   shows **Reconnecting to the TV…** and takes up the TV's video and position
   again; after some minutes it gives up.

Support depends on the exact model and firmware, not the brand. Devices that
announce no video output, such as smart speakers, are left out of the list. A TV
that does not report its volume (for example, with sound on an HDMI-ARC
receiver) keeps volume on its own remote. AirPlay is only a discovery hint; media
is not sent through AirPlay, Miracast or DLNA. YouTube's Lounge API, which starts
and steers the videos, is undocumented and may change independently of YouTFast.
A Cast device identifies itself with a certificate it made itself, so YouTFast
cannot check which device on the local network answers; it sends no account data
to it. The protocol references are the pychromecast, ytcast, casttube and
pyytlounge projects.

The TV's YouTube application and account handle playback, including ads and
access restrictions. YouTFast does not transfer its account session, browser
cookies or local library. With **Skip sponsors (SponsorBlock)** enabled, YouTFast
also checks the TV's position and sends remote seeks over YouTube's Lounge API.
It automatically skips skip-action segments for categories configured as **Skip automatically** (mute segments are not muted on the TV). Keep YouTFast running and
connected; disconnecting or disabling SponsorBlock stops further automatic seeks.
Live streams, paused playback and missing seek telemetry are not
skipped. Checks run about every two seconds near a segment and up to ten seconds
apart when the next one is far, so a skip can come late; the last two seconds of
a segment are left alone. No segment is skipped during an advertisement. This does not block YouTube ads.
Physical TV/Chromecast and native platform qualification remain pending.

Local captions settings and account history-sync rules are not transferred to the
TV;
YouTube on the TV may record its own history. Discovery results and the selected
TV are kept only in memory, except a TV linked with a code. TV addresses, codes
and screen identifiers are never logged, including with verbose logging.

## Your library, with or without an account

**Home** is the newest of your subscriptions — the account's feed or the
device's RSS channels — day-grouped and paged: scroll to the end and more
arrives. Shorts sit on a shelf above the list: the account's are marked
by YouTube, the device channels' come from their Shorts tabs.

**Feed filtering** on **Home** and **Subscriptions** runs locally on this device:
a persistent **Hide watched** chip hides watched videos on Home (including the
Shorts shelf) and from Subscriptions feed activity and card previews; card menus
also offer **Not interested** (hides up to 5,000 videos, dropping the oldest)
and **Don't recommend channel** (blocks up to 1,000 channels, dropping the
oldest), excluding them from Home, Subscriptions, and local recommendations.
Search results and a channel's own page are never filtered. Review or undo
hidden videos (**Clear**) and blocked channels (**Unblock**) under **Settings →
History**.

**Without an account**, YouTFast keeps subscriptions, watch history (with
where each video was left, to resume it), Watch later, and local playlists on
this computer, in `~/.local/share/youtfast/library.json`, and its settings
(video quality, volume, playback speed) in `~/.config/youtfast/settings.json`.
Create, rename, delete, and reorder device playlists from **Playlists** (marked
**On this device** when signed in too), and add or remove videos from the watch
page's **Save** menu or a video card's menu. The home feed comes from each
subscribed channel's RSS. Bring an existing library over from
[Google Takeout](https://takeout.google.com): choose YouTube and YouTube
Music, with JSON as the history format, and import `subscriptions.csv` and
`watch-history.json`. Nothing here touches a Google account. Imports accept
files up to 64 MiB and 20,000 unique subscriptions, and retain the 1,000 most
recent unique history entries. Parsing and merging run in the background.
If the library changes during the merge, retry the import; those newer
changes are never replaced by an older import snapshot.

Under **Settings → History**, **Back up library** exports your device
subscriptions, watch history (including resume positions) and Watch later as a
versioned JSON file (`youtfast-library.json`) via **Export library (JSON)**, or
merges a backup back in via **Import backup** using the same background merge
rules (64 MiB limit, up to 20,000 unique subscriptions, 1,000 most recent
history entries and 5,000 Watch later videos). Accounts and sessions are never
exported. **Export subscriptions** writes your device subscriptions as an OPML
2.0 file (`youtfast-subscriptions.opml`) with each channel's YouTube RSS feed
URL via **Export OPML**.

**Device sync** under **Settings → History** connects two of your computers
directly over Tailscale, NetBird, or a private local network to merge device
subscriptions, watch history (including resume positions), Watch later, device
playlists, hidden videos, and blocked channels. On one computer, select
**New key**, then **Copy key**, and paste it into **Pairing key** on the other.
The devices verify that they share the key and encrypt the connection before
sending any library data. Leave **Other device address** empty and YouTFast
finds your other computers on its own, three ways: it asks the local network
which devices have the same key, it asks the `tailscale` and `netbird`
command-line clients for their peers, and devices that synced tell each other
about the other computers they know. Any one of these is enough: once a
computer meets another one, it meets every computer that one knows, so a new
computer pulls the library of all the others a few seconds after you paste
the key. Devices are searched again every 10 minutes and whenever the known
ones stop answering. On the local network, the question carries only the
listen port and a code proving the key, never the key itself; allow incoming
TCP and UDP on **Listen port** in the firewall. To use one computer only, or
when no search can reach it (the Flatpak can't run the clients), enter its
address (such as `100.64.0.2:38452`). Under **This device**, each displayed
address has an icon for the detected VPN or local network. Click the address
or its copy button, then paste it into **Other device address** on the other
computer. Known container and VM bridges are hidden from this list.
Adjust **Listen port** (`1024`–`65535`,
default `38452`, the same on every computer) or **Sync every** if needed.
Public IP addresses are refused, and YouTube accounts, sessions, alert
timestamps, and settings stay on each computer. Trigger an immediate sync,
which also searches for devices again, with **Sync now** or **Sync devices
now** in the command palette. If you tested an earlier preview of device sync,
update both computers and generate a new key.

**History sync** in Settings → History applies while signed in:

- **Separate** (the default) keeps the Account and This device lists separate.
- **Merged in YouTFast** opens History on **All**, combining both lists without
  duplicate videos. **Account** and **This device** remain available as filters.
  Search filters the combined list; local resume positions and watched notes
  take precedence. Nothing is sent to YouTube.
- **Merged and sent to YouTube** also reports videos that actually start playing
  here, after two seconds of active playback, to the account active when playback
  starts. Quickly passed-over Shorts are not reported. This sends playback reports
  to Google from your account; Google may treat it as automated access. Failed
  reports do not interrupt playback. The account list refreshes when History is
  next opened after a successful report.

The merged list keeps YouTube's day headings. Because account history has day
labels rather than exact watch times, ordering between the two sources is an
approximation; unfamiliar day labels retain account order. The remove button is
available only for videos kept on this device and deletes only that local entry.
Account history stays read-only for deletion. The setting has no effect while
signed out.

An unreadable library or settings file is backed up before defaults can be
saved. A read or backup failure stops startup rather than overwriting the
original. Saves at exit wait for in-progress saves and prevent older queued
snapshots from replacing the final state.

**With your YouTube accounts**, each account is named and kept in the
keyring under its own entry: add several, switch from the account page
or with `a`, and point a browser sign-in at a profile (`Profile 1`,
`Default`, …). The feed, subscriptions, history, Watch later,
liked videos and playlists come from the account. YouTube has no sign-in for
apps like this one, so YouTFast uses the session a browser already has:

- **Your browser's login**: YouTFast reads the browser's YouTube cookies
  through yt-dlp, and reads them again whenever they expire.
- **A cookies.txt file**: exported from a private window, which keeps the
  browser's own session out of it.

The session lives only in the system keyring (Secret Service, Keychain,
Credential Manager), never in a file or the log. **Using an account this way
may be treated by Google as automated access**: the account could be asked to
verify itself, signed out, or suspended. A secondary account is the safe
choice. Subscribing and the device's Watch later act locally. Rating a video or
editing an account playlist through the watch page changes that selected
account, with rollback if YouTube refuses it. History sync can additionally
report started playback to that account when you explicitly choose **Merged and
sent to YouTube**; the default sends no playback reports.

Account changes clear private lists and caches immediately and dismiss open
menus. Pending writes finish on their originating session before switching,
and late responses cannot update the new account's interface. A session
expiration or sign-in failure also discards private responses from the same
pending batch. No client cache is written to disk; only the selected
account's keyring entry can restore its session.

**Remove** signs out the current account immediately and keeps its row until
the keyring confirms that its session was deleted. If the keyring fails, the
account stays listed so you can try **Remove** again.

Logs use fixed diagnostic categories rather than account names, video IDs,
browser profiles, URLs or external error text. This redaction also applies
to dependencies and to `--verbose` / `RUST_LOG`; more verbose logging does
not opt out of privacy protection. Thumbnail downloads are shared between
display and the disk cache, capped at 4 MiB and four million pixels each,
with at most three automatic attempts for transient failures. HTTP 429 honors
`Retry-After` (seconds or HTTP-date); access failures renew the original comment
page once per comment without attaching account cookies to image downloads. Removed images,
unchanged/expired links, unsupported data and exhausted limits show a retry
control. A corrupt cache item can be replaced independently of other images.
The disk cache is pruned during use to 2,000 files and 128 MiB; `no-store`
responses are only kept for the current display.

Application-wide diagnostics persist locally under
`$XDG_STATE_HOME/youtfast/logs` (normally `~/.local/state/youtfast/logs` on Linux).
`youtfast.log` rotates into `youtfast.log.1`; each is limited to 2 MiB. These
files cover the whole application, including image download and decoder failure
categories. They are not uploaded. On Unix the directory is owner-only (0700)
and log files are 0600. The same privacy redactor runs before stderr and files,
including for dependency diagnostics. `--verbose` adds cached/streaming animation
mode categories; there are no per-frame log records. Logging starts when this
binary next owns a running instance; rebuilding does not update an existing
process. To follow the current log on Linux (including rotation):

```sh
tail -F "${XDG_STATE_HOME:-$HOME/.local/state}/youtfast/logs/youtfast.log"
```

On platforms without an XDG state directory, logs use the `logs` subdirectory
of the platform's local application data directory for YouTFast. If opening or writing the
file fails, diagnostics continue on stderr.

Comment GIF/WebP playback uses one decoder worker and one reused texture per
visible attachment, with at most two active attachments. Frames are reduced to
fit 320×200 while preserving aspect ratio. Small animations cache up to about
8 MiB; longer ones continue sequentially instead of retaining every source-size
frame or rejecting the whole clip at a frame-count threshold. Controlled frame,
canvas and texture reservations share a 64 MiB budget; decoder/library/driver
bookkeeping and the ordinary thumbnail cache are additional process memory.
A frame which takes over 200 ms to decode stops further automatic decoding
and retains a preview; this is an observed work limit, not preemption of a
native decoder in the middle of a frame. Offscreen animations are reclaimed,
pause controls stop frame requests, and
finite source loop counts are respected. Decode failures after a successful
frame retain that frame as a preview. External blocks, removed media or an
unusable source may still prevent a preview or playback.

## Local recommendations

On **Home → For you**, open **Local recommendation settings**. Click any
preset **Topics** chip or change the duration, channel preference, or ranking
priority to save immediately and reload automatically after a short pause. Selected preset topics fetch public
YouTube candidates in a separate signed-out search — passing your chosen
duration and recency filter to YouTube — and interleave them with your watch
history so one watched channel does not crowd out your chosen topics. Only the first four
preset topics you select trigger searches; additional preset topics only boost
matching titles or channel names in local ranking. Open
**Custom interests & muted terms** to enter comma-separated interests or muted
title terms (up to 300 characters per field) and press Enter or select
**Apply**. Matching ignores case: preset topics and custom interests boost
matching titles or channel names, and muted terms hide matching titles. A
duration filter excludes videos with unknown length. Duration only filters
existing history-based candidates. Select a topic (or opt in to a custom-interest
search) to fetch new candidates matching the selected duration.

When signed in, YouTube's recommendations remain the default; enable **Use
local ranking instead of YouTube recommendations** to apply these settings to
your feed. Enable **Search YouTube for custom interests without watch history (signed out)** to search for custom interests if
there is no eligible watch history. Enable **Search YouTube for custom interests with watch history (signed out)** separately to search
for them when there is eligible history. Either allows up to three custom terms
within the limit of five topic searches per refresh. Muted terms never leave the
device.

## New-upload alerts

YouTube's own notifications have no API, so YouTFast checks your
subscriptions on a timer instead (every 15 minutes by default; 5, 15, 30
or 60 in Settings). The top-bar bell opens a scrollable list without leaving
the current page; you can check again or clear it there. Opening the bell
marks the current alerts as seen, but keeps them visible during that visit.
Videos found by a check while the list is open appear there and are also
marked as seen.
The Notifications sidebar entry still opens the full page. New uploads can
also appear as desktop notifications. Both checks and desktop notifications
can be turned off in Settings; the first run only starts the clock, so a
fresh install doesn't flood you.

## Interface font

Settings → Appearance → Interface font. **System** (the default) draws
YouTFast with your desktop's own interface font: San Francisco on macOS,
Segoe UI on Windows and, on Linux, the font your desktop is set to use
(GNOME's interface font, GTK's or KDE's setting), else what fontconfig's
`system-ui` names.
**Inter** is the font YouTFast ships with, the same on every computer. The
change applies at once. Other scripts (Arabic, Chinese, Devanagari, ...) are
drawn with the fonts installed on the computer either way.

On Linux the menu then lists the fonts installed on the computer (the ones
fontconfig says can draw English text): type in the menu's field to narrow
the list, and pick one to draw the interface with it. Bold and medium text
use the family's own weights where it has them. If a chosen font is later
removed, YouTFast draws with Inter and says which font is missing; pick
another in the same menu. Windows and macOS offer System and Inter only.

If the system's font cannot be found or read, YouTFast draws with Inter and
the Appearance group says so. **Report this** opens your browser at a new
GitHub issue with the YouTFast version, your operating system, the desktop
session, the font your desktop is set to use and what `fc-match system-ui`
prints already written in; you read it,
add the font your desktop uses, and decide whether to submit. YouTFast sends
nothing by itself. The player's time keeps Inter's fixed-width digits with
either choice, so it does not jiggle while it counts.

## Themes

Settings → Appearance. **Interface style** chooses between twelve visual styles
applied live: **Cupertino Quiet** (the default), **Liquid Glass**, **Cinema
Minimal**, **Warm Studio**, **Adwaita (GNOME)**, **Fluent Mica**, **Industrial
(Braun)**, **Technical (Tiling)**, **Tactile Modern**, **Material Tonal**,
**Paper**, and **Classic** (the original layout and timing). Built-in dark and
light themes adapt their colours to the chosen style, while custom palettes and
Omarchy themes keep their own colours and adopt the style's surfaces, tonal
elevation, corners, borders, floating player dock, and transitions.

**Automatic** follows the Omarchy desktop's theme
live on Linux, and is dark elsewhere. **Dark** and **Light** are YouTFast's
own colours. The eight shared palettes (Catppuccin, Nord, Rosé Pine, Tokyo
Night, and more) are installed into `~/.config/youtfast/themes` on the
first run as plain JSON files you can edit, copy or delete; add your own
there in the same format (a `base` plus named colours, see
[fastframe-theme](https://github.com/crmne/fastframe)). A source build does
not activate the Omarchy hook (`contrib/omarchy/youtfast-theme`). Native Linux
packages include it for optional installation. Flatpak does not activate host
hooks or implicitly read host themes. Native theme following also works without
the hook where theme files are accessible.

## About and updates

Settings → About shows the installed YouTFast version, license, and bundled
changelog, and checks GitHub Releases for newer stable versions on startup and
every 12 hours while open:

- **Notify about new versions** (on by default) sends a system desktop
  notification when a new release is published and highlights Settings in the
  sidebar, with quick actions in the notification toast to update, open About,
  or **Restart now** once ready.
- **Automatic updates (minor and patch)** (off by default) automatically
  downloads, verifies (SHA-256 against the release's `checksums.txt`), and
  installs minor (`0.x.0`) and patch (`0.0.x`) updates in the background for
  user-writable installs (native Linux, Windows setup/portable, macOS `.app`),
  then displays the changelog of what changed in Settings → About.
- **Installation-method matching**: Arch `pacman` installs update via
  `pkexec pacman -U` on click (never unattended in the background), Windows
  setup/portable installs stage and apply cleanly on restart/exit so loaded
  DLLs are never left mismatched, and sandboxed Flatpak installs notify and
  provide a one-click command copy in Settings → About.
- **Major versions (`x.0.0`)** never install automatically; they require
  clicking the **Update** button in the app to confirm and install the release.

## Downloads

Downloads are off by default. Open **Settings → Downloads** and turn on
**Enable downloads**; the first time you enable it, YouTFast shows a one-time
notice reminding you to download only content you have the right to keep (your
own uploads, Creative Commons, or public-domain videos) and that YouTube's
terms do not allow downloading other content. Clicking **I understand** turns
the feature on. Disabling it later pauses active and queued transfers without
deleting your saved records or files.

Downloads always run signed out through `yt-dlp` with `--ignore-config`, so
account cookies and external `yt-dlp` configuration files are never used.

- **Starting a download**: click **Download** next to **Save** on a watch page
  to pick a format (**Best up to 1080p**, **Best up to 720p**, **Best up to
  480p**, **360p (single file)**, or **Audio only**), or choose **Download**
  from a video card's context menu (uses **Default quality**). You can also run
  **Download this video** from the command palette.
- **Batch downloads**: playlists, **Watch later**, and a channel's **Videos**
  tab show **Download all (N)** when downloads are enabled, skipping videos
  already downloaded or queued and capping each batch at 200 videos behind a
  confirmation dialog.
- **Multi-select in video lists**: video listings (search results, playlists, a
  channel's **Videos** tab, **Watch later**, **Liked**, **History**, **Home**,
  and **Subscriptions**) offer a **Select** toggle. In selection mode, cards
  show checkboxes instead of opening the video: click toggles a card,
  Shift+click selects a range, `Ctrl+A` (`Cmd+A` on macOS) selects all loaded
  rows, and `Esc` exits selection mode. The top selection bar offers
  **Download** (when downloads are enabled, using the same 200-video
  confirmation dialog), **Add to queue**, **Watch later**, and **Clear**.
- **ffmpeg**: merging separate video and audio streams (480p, 720p, and 1080p,
  saved as MP4 when the streams allow it or MKV otherwise) requires `ffmpeg` on
  `PATH`. YouTFast checks for `yt-dlp` and `ffmpeg` under **Settings →
  Downloads → Required tools**. When `ffmpeg` is missing, only **360p (single
  file)** and **Audio only** are offered.
- **Subtitles and chapters**: when `ffmpeg` is available, YouTFast embeds video
  chapters automatically. Turning on **Save subtitles** (off by default under
  **Settings → Downloads**) also downloads captions in your player caption
  languages and the original track: with `ffmpeg` they are embedded into the
  video file; without `ffmpeg` they are saved beside the video as `.vtt` files,
  loaded automatically during offline playback, and deleted with the video when
  you choose **Delete file**.
- **Queue and limits**: YouTFast runs **Simultaneous downloads** (default 1,
  configurable 1–3), spaces consecutive starts by 2–6 seconds, and shares the
  app's YouTube request pause. **Speed limit** (**Off** by default, or **1 MB/s**,
  **2 MB/s**, **5 MB/s**, **10 MB/s** under **Settings → Downloads**) caps total
  download bandwidth divided across simultaneous downloads and applies to jobs
  started afterwards. If YouTube limits requests, transfers pause in
  **Waiting for YouTube** and resume once the circuit is ready (or click **Try
  now** after the cooldown). Queued downloads resume automatically after a
  restart; paused downloads keep their partial files until resumed, while
  cancelling deletes partial files. **Notify when finished** (on by default)
  shows a desktop notification when each download completes.
- **Indicator and Downloads page**: the top bar shows a download indicator with
  a progress ring, active count badge, warning state when waiting on YouTube,
  and completion dot. Clicking it opens a compact popover (up to 5 items) with
  **Pause all** / **Resume all** and **See all downloads**. The **Downloads**
  page (also in the sidebar when enabled and in the command palette) groups
  items into **Downloading**, **Queued**, **Paused**, **Finished**, **Failed**,
  and **Deleting…**, with actions to **Pause**, **Resume**, **Remove**, **Retry**,
  **Watch**, **Show in folder**, **Remove from list**, or **Delete file**.
  Queued items can be reordered with **Move up**, **Move down**, **Move to
  top**, or drag-and-drop without affecting active transfers.
  **Remove from list** keeps the files for a finished download. **Delete file**
  deletes its media, saved subtitles and thumbnail. **Remove** on an unfinished
  download stops it and clears its partial files and any saved files it left.
  **Clear finished** asks you to confirm the number of downloads to delete.
  Each row stays until its files are deleted. If deletion fails, that row stays
  available for another attempt.
- **Offline playback**: opening a downloaded video anywhere in the app plays
  the local file directly without `yt-dlp` or network requests (the player's
  quality menu is hidden for local files). When the network is unavailable, the
  watch page displays the saved metadata (description, chapters, date, and
  views) with an **Offline: showing saved details** note, and thumbnails fall
  back to the saved local copy.
- **Where files go**: media files are saved to your platform Videos folder
  under `YouTFast` by default (changeable under **Settings → Downloads →
  Download folder**). Queue records (up to 500 entries) are stored in
  `downloads.json`, saved thumbnails in `<data>/downloads/thumbnails/`, and
  in-progress partial files in `<cache>/downloads/partial/<id>/`.
- **Flatpak**: the Flatpak sandbox grants write access only to
  `xdg-videos/YouTFast` (`--filesystem=xdg-videos/YouTFast:create`) and does
  not bundle the `ffmpeg` CLI, so Flatpak installs offer **360p (single file)**
  and **Audio only** downloads.

## Help

If YouTube limits requests or asks you to prove you are not a bot, YouTFast
pauses new YouTube requests to avoid a longer block. The notice shows how much
time is left. **Retry** and **Load more** are disabled where they would
contact YouTube, but you can still reveal rows already loaded. When the
countdown ends, retry playback or a listing, open a video, or submit a search so one
request can check whether YouTube is accepting requests again. Background
requests resume only after a successful check. This starts with a two-minute
wait and gets longer if YouTube still refuses the check.

Waiting gives YouTube time to lift the temporary limit. If the next try is
still blocked, using a different network can help: the limit can apply to a
shared public IP address. Changing networks does not skip the app's countdown.

YouTube refuses a video's streams for a few seconds after handing them out
(until their `available_at` time). libmpv 0.42+ (with Lua) waits for that time;
with older libmpv, YouTFast retries a refused stream after 0, 1, 3 and 7
seconds instead, so a video can start a few seconds later than on 0.42.
Upgrading libmpv to 0.42+, or using the Flatpak, waits for the stream directly
instead of retrying.

If playback shows **"Could not play this video. The player did not identify the
cause. Try reopening the video."**, the stream was still refused after about 11
seconds of retries, or something else failed: follow the
[installation troubleshooting steps](install.md#if-something-goes-wrong).

Read [CONTRIBUTING.md](../CONTRIBUTING.md) for bug reports and
[SECURITY.md](../SECURITY.md) for private account/security issues.
