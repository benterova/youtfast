# YouTFast architecture

A native Rust + egui YouTube client. No browser engine, telemetry, hosted
backend or YouTFast-operated account system.

[AGENTS.md](../AGENTS.md) defines engineering constraints;
[CONTRIBUTING.md](../CONTRIBUTING.md#checks) defines checks;
[youtube-api-format.md](youtube-api-format.md) records InnerTube format changes.

## System boundaries

![YouTFast architecture overview](architecture-overview.svg)

Solid arrows show runtime request, event, and command dispatch. Dashed arrows
show background extraction hooks and encrypted keyring access. The application
runs locally with no hosted backend, no browser engine, and no telemetry.

Desktop services additionally contact GitHub Releases for updates; casting
contacts the selected TV and YouTube's Lounge service. The application is not
Rust-only at runtime: playback needs libmpv 0.42+ with Lua and current yt-dlp.
See [runtime requirements](../README.md) and [distribution](distribution.md).

## Crate layers

Arrows express the **allowed downward dependency direction**, not every edge
in Cargo. A crate must not depend on its own or a higher layer.
`python3 tools/arch_check.py` reads this diagram as the policy and checks
every dependency kind in `cargo metadata` against it; a new crate goes into
the diagram in the same change.
Keep one numbered node per layer and link consecutive layers from highest to
lowest. The quick check covers direct path dependencies on every target,
including build and test dependencies. `python3 tools/guardrails.py --resolved-only`
also follows resolved package IDs through external packages with all features
enabled; Cargo may need to fetch sources.

Layer order is necessary but not sufficient. Views dispatch actions instead of
depending directly on the backend or an HTTP client. Core and logic stay free
of transport, async runtimes and rendering libraries. Public HTTP must not
depend on credential stores. Storage may use egui directly in tests only.

```mermaid
flowchart TB
    L7["7 · youtfast<br/>CLI entry point & offline demo harness"]
    L6["6 · youtfast-ui<br/>egui views, watch layout & player presentation"]
    L5["5 · youtfast-app<br/>Application state reducer, action queue & MPRIS"]
    L4["4 · youtfast-backend & youtfast-cast<br/>Tokio async runtime, SaveGate & TV casting"]
    L3["3 · youtfast-logic & youtfast-youtube<br/>Pure domain decisions, InnerTube client & RSS feeds"]
    L2["2 · youtfast-storage & youtfast-desktop<br/>Library, settings, platform keyring & single-instance IPC"]
    L1["1 · youtfast-core & youtfast-http<br/>Domain models, URL parsing, privacy filters and public HTTP transport"]
    L0["0 · youtfast-i18n, youtfast-mpv & youtfast-appearance<br/>Compiled locales, libmpv FFI & theme palettes"]
    L7 --> L6 --> L5 --> L4 --> L3 --> L2 --> L1 --> L0
```

The root `Cargo.toml` owns package fields, dependency versions/features,
profiles and patches; crates inherit them with `.workspace = true`.
A module needing a higher layer belongs in that higher layer.

### Source map

All paths below are relative to [`crates/`](../crates/).

| Crate | Entry points and responsibility |
|---|---|
| `youtfast` | `src/main.rs`: startup; `src/cli.rs`: production arguments; `src/demo.rs`: offline harness and extended Clap options behind `demo`; `build.rs`: Windows icon embedding and PNG extraction from the packaged ICO |
| `youtfast-http` | Public downloads on blocking workers, using pooled reqwest clients and a shared single-worker I/O runtime. Bounded metadata reads and streaming archive verification. |
| `youtfast-ui` | `frame`: shell with `topbar`, `sidebar`, `shortcuts` and `toast`; `palette`: command palette modal; `player`, `watch`, `downloads`, `library`, `widgets`, `settings`, `account`: presentation; `tablet`: the touch interface, with `tablet::gesture` (what a finger on the video means) and `tablet::journey` (where the video is between page, corner and full screen); `motion`: transitions, which move and fade shapes already painted in this frame or copied from an earlier one and ask for frames only while something moves; `bench`: frame-cost harness |
| `youtfast-app` | `App`: runtime handles; `state`, `snapshots`, `history_cache`, `listing_caches`: view state; `lifecycle`, `frame`, `events`, `apply`: startup, frame loop, backend events and actions; `loading`, `watch`, `downloads`, `selection`, `accounts`, `notifications`, `player`, `images`, `dearrow`, `device_sync`, `now_playing` |
| `youtfast-backend` | `lib`: interface handle; `protocol`: `Command`, `Event`, `Slot`; `runtime` and `context`: worker startup and shared state; `dispatch`: task ordering; `commands/`: routing and domain handlers; `loading`: deadlines and cancellation; `recommendations`: For you candidates; `sessions`: account changes; `persistence`: background writers and final saves; `downloads`: signed-out download queue manager; `sync`: direct peer-to-peer device library listener and client |
| `youtfast-cast` | `src/lib.rs`: requests and their worker; `connect`: from a tap to the video on the TV, with the time limit and the way on of each step; `castv2`: Google Cast channel; `dial`: discovery/app lifecycle; `lounge`: YouTube on TV transport |
| `youtfast-youtube` | `backoff`: shared request circuit; `innertube`: data/account API; `ytdlp`: extraction JSON; `download`: signed-out yt-dlp runner, line parser and progress tracker; `extras`: captions/storyboards; `thumbs`: bounded image cache; `sponsorblock`: segments; `dearrow`: community titles/thumbnails |
| `youtfast-logic` | `alerts`, `history`, `recommend`, `video_tabs`, `warm_pool`: pure decisions over application data |
| `youtfast-storage` | `library`, `settings`, `downloads`, `recommendations`, `account`, `takeout`, `backup`, `sync`, `paths`: persistence, disposable local recommendation cache, credentials, imports, exports and device sync |
| `youtfast-desktop` | `instance`: single instance; `diagnostics`: redacted logs; `updater`: verified release installation |
| `youtfast-core` | `model`, `download`, `util`, `links`, `privacy`: shared types, formatting, URL parsing and controlled errors; no IO or drawing |
| `youtfast-i18n` | Build script compiles catalogs from `assets/i18n` |
| `youtfast-mpv` | `ffi`: client API 2.x; `Mpv`: handle ownership and native calls; `loading`, `controls`, `events`, `tracks`: load options, playback commands, event ordering and status; `render`: OpenGL video surface; `memory`: Linux/glibc allocator tuning, heap trimming and system memory pressure |
| `youtfast-appearance` | `theme`, `icons`, `icon_loader`, `desktop_font`, `coverage`: palette, transitions, installed fonts, the bundled emoji and fallback faces, colour emoji, and desktop integration. `build.rs` rasterizes the white Lucide SVGs into 128 px alpha masks (the largest icon, 32 pt, at 4× scale); `icon_loader` serves them at the physical size egui asks for, so production has no runtime SVG renderer |

Feature modules keep their public paths stable and delegate to private submodules.
For example, `youtfast-backend::downloads` owns the queue, `control` processes
pause, cancellation and deletion, `runner` executes downloads and `files`
handles local files. `youtfast-storage::settings` keeps the serialized settings
together while its children own playback, theme, sync, recommendations, downloads
and sidebar options. In `youtfast-storage::library`, `serialization` reads the
stored form, `import` merges backups and Takeout, and `device_sync` and `merge`
reconcile peer snapshots. In `youtfast-ui::watch`, layout, video, actions,
menus, comments, Shorts and the queue are separate views. `palette` keeps
its candidate cache separate from command discovery, search, focus, keyboard
navigation and drawing. `youtfast-appearance::theme` separates interface styles,
palette construction and derivation, desktop integration and font selection.

In `youtfast-app`, `loading::requests` sends requests and `loading::fill`
applies replies. `watch` owns opening videos, tab transitions, local playback,
preloading, buffering, fallback and player events. `player` coordinates
picture-in-picture, controls and SponsorBlock.

## Startup and one frame

```mermaid
sequenceDiagram
    participant Main as main
    participant App as App / interface thread
    participant Views as ui::frame
    participant Backend as Backend / Tokio thread
    participant Mpv as Mpv
    Main->>Main: Parse CLI, single-instance handoff, logs
    Main->>Main: Start SystemFonts worker
    Main->>App: App::new with youtfast_ui::frame callback
    loop Each frame
        App->>App: App::logic / poll events and desktop input
        App->>Mpv: Poll status
        App->>App: Playback, prefetch and suggestion ticks
        App->>Views: App::ui calls the injected Views callback
        Views-->>App: Actions, only view-local state mutates directly
        App->>App: App::apply after drawing
        App->>Mpv: Immediate playback controls
        App->>Backend: Commands for slow work
        Backend-->>App: Events carrying session epoch, request repaint
        App->>App: Reject stale generations and private session events
    end
```

The callback avoids a Cargo dependency from `app` to `ui`. Views never call the
backend. Requests use one current generation per `Slot`; `model::Source`
distinguishes account and device listings.

| Boundary | Contract |
|---|---|
| Interface thread | No network, imports, credential-store calls or notifications; slow/blocking work runs on the backend or its blocking workers |
| Exit | `App::on_exit` performs the final save, through the same `SaveGate` as background writers |
| FFI | Production `unsafe` is confined to `youtfast-mpv`; the UI benchmark's test-only allocator is the exception |
| Logging | External errors become fixed `privacy` messages; every log record passes `diagnostics::redact_log`, including verbose mode |
| Log targets | Every crate starts with `youtfast`, matching application log filters/redaction |

## Playback and the video surface

```mermaid
flowchart TB
    Open[Open a watch URL] --> Hook[mpv ytdl hook]
    Hook --> Extract[yt-dlp extracts signed out]
    Extract --> Result{Extraction accepted?}
    Result -->|Yes| Wait[Wait for format available_at:<br/>mpv 0.42 hook, or ffmpeg retrying 403]
    Result -->|Bot check or 429| Cooldown[Pause new YouTube requests]
    Result -->|Age restriction or unavailable| Account{Browser account available?}
    Account -->|Yes, once| Retry[Retry via cookies-from-browser]
    Retry --> Wait
    Account -->|No, or cookies.txt account| Error[Controlled playback error]
    Retry --> RetryResult{Retry accepted?}
    RetryResult -->|Yes| Wait
    RetryResult -->|No| Error
    Wait --> Decode[mpv decodes video stream]
    Decode --> FBO[OpenGL render API draws into framebuffer]
    FBO --> Blit[egui_glow callback blits inside the video rectangle]
```

A failed retry also ends in the playback error. Bot checks and rate limits
never trigger the signed-in fallback. `account::ytdl_browser` supplies
the browser/profile and Linux keyring selection; account cookies are not
attached to normal extraction. Updating yt-dlp can fix extraction without an
application release. On the matching `Loaded` event, the app takes the hook's
extraction JSON and removes the libmpv property before `ytdlp::ytdl_loaded`
parses the owned result. Warm players need not retain the raw extraction.
YouTube refuses a stream with HTTP 403 until its `available_at`; the ytdl hook
of libmpv 0.42+ waits for it, and `STREAM_OPTIONS` (mpv's `stream-lavf-o`) has
ffmpeg retry the 403 for up to about 11 seconds on older libmpv
([YT-9](youtube-api-format.md#yt-9-streams-refused-until-available_at-2026-11-17)).

Cold tabs can reopen a cached stream without running yt-dlp. If the cached
stream fails to open, the yt-dlp fallback keeps the original playback permit
and its deadline. Turning captions on during direct playback reloads through
yt-dlp at the current position and keeps the paused state.

```mermaid
stateDiagram-v2
    [*] --> Waiting
    Visible --> Waiting: VideoSurface forget() on open, retry or stop
    Waiting --> Waiting: Drop old framebuffer on next draw, show black backing
    Waiting --> Visible: New file loaded AND fresh non-redraw frame
    Visible --> Visible: Redraw retains the last picture
    Waiting --> Waiting: Failed load never reveals the previous video
```

| Player/render invariant | Implementation |
|---|---|
| Quality | `mpv::FORMAT` follows the selected quality; Auto is bounded to 1080p |
| Buffer budget | Standard: up to 60s ahead (`demuxer-hysteresis-secs=30`), capped at 150 MiB ahead / 50 MiB behind; Compact: up to 30s ahead (`demuxer-hysteresis-secs=15`), capped at 50 / 20 MiB, selected by `Settings::playback_buffer` |
| Memory reclamation | On Linux/glibc, `memory::configure_allocator` bounds per-thread arenas and `M_MMAP_THRESHOLD` (128 KiB), `Mpv` clears `ytdl_hook` JSON on `stop`, emits `Event::Idle` and calls `malloc_trim(0)` on file end / confirmed idle, and `VideoSurface::release_if_idle` deletes the offscreen FBO and runs a `MPV_RENDER_PARAM_SKIP_RENDERING` render pass on the GL thread after mpv confirms idle so `vo_libmpv` frees its internal video textures |
| GL lifetime | Create lazily with the GL context current; fast local video loads wait for the first render callback before opening the file; free in `App::on_exit` before mpv; dropping a surface never frees GL objects without a context |
| Scrolling | The first accepted frame uses an offscreen target. An unclipped, full-window video can then render directly to the default framebuffer while the interface is quiet: the back buffer is not preserved, so mpv renders a direct picture again on every repaint, and three repaints without a new frame within a second (`render::Redraws`) return to the offscreen blit until a whole second passes without them. Other views keep a full-sized offscreen target and restore egui's scissor before blitting. Fully clipped surfaces release the target and redraw from mpv on return. Waiting for a file does not allocate a target. |
| Adaptive streaming | `watch::BufferPolicy` samples recent compressed bitrate at most every ten seconds. Resolution floors and 25% bitrate headroom stay within the selected byte ceilings. A buffering interruption, including one after a seek, restores those ceilings until a minute passes without buffering; adaptation then resumes. |
| Aspect | Size from `Status::video_aspect` (`video-out-params/aspect`, after autorotate) |
| Native integration | Pass Wayland/X11 display handles to mpv for hardware-decoding interop; the eframe fork exposes `CreationContext::get_proc_address` |
| End of video | `keep-open` makes `eof-reached`, not an end-file event, the playback completion signal |
| Next video | Queue first, then Up next, then related; playlists keep mixed video and Shorts order, while standalone Shorts loop with `loop-file` |

In audio-only mode or with a playback error (including timeout), the root UI
invalidates the picture and schedules deletion of the active RGBA8 target on
the GL thread. Neither state implies mpv is idle. Returning to a loaded local
video re-arms frames without waiting for another file-loaded event.

The Linux/glibc RSS reclamation probe is ignored in the default test suite:
its absolute memory thresholds depend on the host allocator and environment.
Run it explicitly with
`cargo test -p youtfast-mpv repeated_video_load_reload_stop_reclaims_rss_after_idle -- --ignored`.

Keep the egui/winit fork revisions coordinated. The mini player must continue
drawing when the watch page is absent: an undrawn render-API output stalls.
Closing it pauses playback; desktop Play returns via `App::show_playing`.
`Settings::scroll_miniplayer` also allows handoff when the inline player scrolls
completely out of view; returning sets `State::watch_scroll_to_video`.
When both destinations queue the same surface in one viewport pass, the
fully clipped callback yields to the visible one before touching mpv or GL.
Without a visible destination the callback consumes due frames with a timed
mpv skip, without allocating or drawing a target. On return it redraws the
retained frame even if paused and the framebuffer size has not changed.
Pop-out picture-in-picture opens a deferred viewport (requesting always-on-top
where supported). Wayland compositors can match its `youtfast-pip` app ID.
Alongside the in-window mini player, `player::pip` uses `eframe`'s `glow` backend;
the backend shares one OpenGL context across viewports while switching surfaces,
and `VideoSurface::set_viewport` routes `frame_ready` repaints to the active
viewport.
Client-event wakeups always target root, which drains them in `App::logic`.

```mermaid
stateDiagram-v2
    Inline: Inline Player (aspect-aware 16:9 box)
    Theater: Theater Mode (full content width)
    Fullscreen: Fullscreen Window
    Mini: Floating Mini Player (PiP)

    Inline --> Theater: Toggle theater mode
    Theater --> Inline: Return to standard
    Inline --> Fullscreen: Fullscreen toggle / double-click
    Theater --> Fullscreen: Fullscreen toggle
    Fullscreen --> Inline: Exit fullscreen
    Fullscreen --> Theater: Exit fullscreen
    Inline --> Mini: Scroll out of view / Navigate away
    Mini --> Inline: Click mini player / Desktop play / Scroll back
    Mini --> [*]: Close mini player (pauses playback)
```

## YouTube data and parsing

Paths in this diagram are inside `youtfast-youtube::innertube`.

```mermaid
flowchart TB
    Client["client.rs<br/>HTTP, SAPISIDHASH, visitorData, protobuf/base64"]
    Client --> Discovery["discovery.rs<br/>Search filters + suggestions"]
    Client --> Channel["channel.rs<br/>Tabs, sorting, header, About"]
    Client --> Account["home.rs + playlist.rs<br/>Recommendations and playlists"]
    Client --> Writes["edit.rs + history_sync.rs<br/>Ratings, saves, opt-in history reporting"]
    Client --> Watch["watch.rs<br/>Details, comments, chapters, player metadata"]
    Client --> RSS["rss.rs<br/>Public Atom feeds via roxmltree"]
    Discovery --> Items["items.rs<br/>Cards, channels, playlists, history, rich-text spans"]
    Channel --> Items
    Account --> Items
    Watch --> Items
    Items --> Model["core::model<br/>Application types, not raw JSON"]
    Watch --> Extras["extras.rs<br/>Storyboard previews + in-memory captions"]
```

Arrows here show data/processing paths. The client pins its web version and
user agent in source: no version discovery, disk cache or response reports.
`visitorData` is fetched once per client; a refused client version requires a
source update. Requests use English/US (`hl`, `gl`); history maps only exact
Today/Yesterday headings to UTC dates, preserving other headings and account
order when merging device resume metadata.

| Parser/transport contract | Detail |
|---|---|
| Changing response layouts | `items::UnrecognisedItems` reports unknown list renderers; an empty parsed page warns instead of hiding a layout change |
| Channel pagination | `More::owner` fills missing channel identity/avatar, preserving collaborators' own identity |
| Shorts owner metadata | Account-feed Shorts participate in channel blocking when an owner ID is present on the card or another copy of the same video; an ownerless Short can still be hidden individually. |
| Live chat | The watch page's `conversationBar` holds the first continuation, or why there is none. `live_chat/get_live_chat`, signed out, answers with actions, the next continuation and the wait before it. An answer without a continuation is the end. Polled only while drawn on a visible, unlocked screen; at most 200 messages are kept, 400 while older ones are read. Read only |
| Comments | `commentSurfaceKey` resolves attachments and voice transcripts; written content wins over a transcript; thread priority marks pinned comments |
| Continuations | Both endpoint and button forms can load comment replies/pages; authenticated continuations keep their session context |
| Links in rich text | `Span` maps same-video timestamps, including `0:00`, to seeks; other video/channel/web links retain their target |
| TLS | All HTTP transports use `reqwest`. InnerTube uses the OS verifier (`rustls-platform-verifier`, cached process-wide via `PLATFORM_TLS`); thumbnails, DeArrow, SponsorBlock and the updater use `youtfast-http` with Mozilla roots, isolated from authenticated clients. Only thumbnails automatically follow redirects. The updater validates each destination. DIAL LAN HTTP reuses a plain client. The Google Cast channel (`castv2`) is not HTTP: it uses `rustls` directly, only to local addresses, and accepts the certificate the device made itself, as every sender must; it carries no account data. |
| History sync | Explicitly opt-in; one report per playback after two seconds of active play, bound to the session at playback start; HTTPS YouTube tracking hosts only, no redirects |
| SponsorBlock | Off by default; requests use the first four hex digits of the video ID's SHA-256, never the full ID; per-category behaviors (`auto_skip`, `manual_skip`, `seek_bar_only`, `ignore`) apply to `skip` and `mute` segment actions |
| DeArrow | Off by default; branding requests send the first four hex digits of the video ID's SHA-256, cap the decoded response at 1 MiB and keep only the selected branding in a bounded in-memory cache (`DEARROW_CACHE_LIMIT`); optional community thumbnails from `dearrow-thumb.ajay.app` send the video ID and are kept in memory only (`thumbs::is_memory_only`), never written to disk. Disabling thumbnails revokes their queued requests and outstanding replies; disabling both switches also revokes branding lookups |



A history-report failure is `NotReported`, with no URLs, cookies or response
body exposed. Playback extraction remains independent of history reporting.
Response-format fixtures belong in [`tests/youtube_api/`](../crates/youtfast-youtube/tests/youtube_api/)
and module tests; format-change records and live-check instructions live in
[youtube-api-format.md](youtube-api-format.md).

### YouTube request pause

`youtfast-youtube::backoff` holds one in-memory circuit for the process. The
backend creates the gate once. Every YouTube-bound client must be derived from
that gate: use `rp.public_client()` for signed-out work such as topic searches,
`rp.fresh_session()` for account changes, and pass the same gate to other
YouTube transports. Never create an independent `Client::default_client()` for
a backend feature. Account epochs still gate private results. InnerTube POSTs and GETs (including
RSS, timed text and watch metadata) acquire permits before sending; new mpv
loads, reloads and signed-in fallbacks use the same gate synchronously through
`Backend`. A YouTube HTTP 429, bot check, Google `/sorry` redirect or an mpv
`BotCheck` / `RateLimited` opens it. Existing requests can finish, but their
successes do not clear the pause. The delay doubles from 2 to 4, 8, 16 and 32
minutes, then caps the local backoff at 60 minutes; a longer `Retry-After`
header wins.

Once the deadline expires, an explicit search or listing refresh, video open
or playback retry can claim the single probe. A listing load and all its
children share one authorization; RSS and local recommendation fan-out wait
for the first probe to finish, then start the remaining requests only if the
circuit is ready. Autoplay, automatic refreshes, suggestions, prefetch and
auto-loaded watch panes never probe. Explicit listing pagination can probe,
unlike automatic pagination; revealing already-loaded rows remains local.
A successful probe closes the circuit; an inconclusive or cancelled probe
releases the slot for another deliberate attempt, not for background traffic.
A playback probe cancels its own mpv load after 45 seconds without a terminal
result. A probe that hits the limit opens the circuit for the longer delay. After a playback
bot check, the next admitted manual probe of that video uses the configured
browser session if available. A recognized age restriction proves the probe
reached YouTube and closes the circuit; its signed-in fallback retains the
intent of the original open. The backend sends account-independent status
events to the app; the views only render the
notice, countdown and Retry availability from that state.

Thumbnails, avatars and storyboard sprites on YouTube's CDN obey the main
pause on cache misses. A CDN 429 starts a separate shared deadline for CDN
misses, honoring `Retry-After`, so an image-only throttle doesn't stop video
or listing requests. Cache hits are never paused. Lounge HTTP requests use the
main gate without probing; local DIAL and Google Cast controls and unrelated
services such as GitHub release checks are unaffected.

## Local recommendations

Home requests account recommendations by default when signed in. The device
feed is a fallback or an explicit choice. Once the device fallback is on
screen, preference edits keep using it; an explicit refresh, source change
or session change can try the account feed again. Local preferences persist
immediately, supersede any pending local load, and trigger a new local load
after a 600 ms pause. A device library import or the first eligible watch
invalidates a local result or a pending first page, but preserves ready account
recommendations and their pagination. A change in eligible-history state
revokes pending topic searches even when For you is offscreen.

The backend supplies signed-out history-related candidates and public
topic-search candidates (when preset topics are selected or custom-interest
search is opted in, both using a signed-out client derived from the shared
request gate, with topic searches forwarding duration and recency options to
YouTube search), and the current time. Seed lookups, topic searches and date
fallbacks share a budget of three concurrent requests, with starts spaced by
200 ms. The backend stops starting misses when one HTTP timeout no longer fits,
then ranks completed batches before the load watchdog. On cold local loads, once
the first three non-empty candidate batches arrive while slower lookups are
still running, the backend emits one early partial `Payload::ForYou` batch; when
the final ranked batch lands, the app preserves the first ten visible cards at
the top (refreshing their metadata and reconciling `State::selection`) and
appends the rest to avoid layout jumps under the cursor.

The backend keeps up to 64 successful, unranked candidate pages in memory
(fresh for 30 minutes, stale-reusable for up to 24 hours, evicting the oldest
first) and persists these public pages through a serialized background writer to
`paths::Dirs::recommendations_cache` (`recommendations.json`, `0o600`, capped at
4 MiB with oldest-page pruning, loaded on the backend thread before the first
command). Seed pages are keyed by video ID and signed-out topic pages are keyed
by query and search options (including duration and date), remaining independent
of account sessions and only used for currently authorized queries. Local
ranking changes (`RecommendationCacheMode::CacheOnly`) reuse cached candidates
(falling back to stale entries rather than blanking the view) without fetching.
Normal loads (`PreferCache`) serve fresh cached pages with zero network
requests, or immediately emit a preview from stale cached pages while fetching
fresh replacements in the background. Explicit refreshes on For you (`Refresh`)
bypass fresh cache entries to fetch new candidates. If local filters reject a
cached Month page, a ranking-only load can use a cached Any-time page, and an
explicit load can fetch that fallback if it is missing.

At startup, `App::new` dispatches session restoration (`Command::Switch`) or
the initial Home load before initializing libmpv and secondary background
services so network/cache work overlaps with player setup. While an account
sign-in or startup restore is in flight (`AccountState::SigningIn`), Home
defers signed-out loads until the session resolves. While the visible For you
tab is still loading (including during a partial batch), Home defers the
background subscription feed so RSS and Shorts traffic do not compete with
recommendations, starting it once For you settles or immediately if the user
switches to a subscription filter chip.

The pure `youtfast-logic::recommend` filters, scores and interleaves history and
topic lanes without I/O or metadata lookups. The editor, settings sanitization
and term parsing share the same character limit, and selected preset topics are
deduplicated and bounded per refresh. Custom-interest searches require a separate
opt-in when eligible watch history exists; the legacy opt-in only covers the
absence of eligible history. Muted terms are never sent. Settings and
account recommendations are not synced by this feature.

## Persistence and account isolation

```mermaid
sequenceDiagram
    participant App as App
    participant Backend as Backend::send
    participant Watch as Snapshot watch channels
    participant Writer as Background writers
    participant Gate as SaveGate per file
    participant Disk as Atomic JSON files
    App->>Backend: Library/settings snapshot
    Backend->>Watch: Publish latest snapshot directly
    Watch->>Writer: Changed snapshot
    Writer->>Gate: Serialize write
    Gate->>Disk: write_atomic
    App->>Gate: Exit save_final
    Gate->>Gate: Wait for earlier writes, seal against later snapshots
    Gate->>Disk: Final library/settings snapshot
```

| Stored data | Location and guarantees |
|---|---|
| Library | `paths::Dirs::library`: device subscriptions, history/resume positions, Watch later, hidden videos and blocked channels, and device-only playlists (`local-` prefix, up to 200 playlists × 5,000 videos). Resume timestamps are pruned with history. Legacy device-scoped playlist IDs are replaced with randomly generated IDs and atomically saved at startup before syncing. |
| Feed filter persistence | Rebuild indexes on deserialization, keeping the newest 5,000 unique hidden video IDs and 1,000 unique blocked channels. |
| Device sync | Optional peer-to-peer sync over Tailscale, NetBird, or private LAN addresses. Local addresses shown in Settings (`sync::local_sync_endpoints`) exclude container/VM bridges, classify VPN interfaces (Tailscale, NetBird, WireGuard, ZeroTier, generic VPN, or local network), and are refined off the UI thread from `tailscale`/`netbird status --json` (`DeviceSyncAddresses`) so macOS `utunN` and renamed adapters show the right VPN icon. `youtfast-backend::sync::transport` completes a Noise `NNpsk0` handshake with a generated 256-bit pairing key before either endpoint sends an encrypted library snapshot. Without a peer address a round finds devices three ways: `sync::discovery` reads `tailscale status --json` and `netbird status --json` (parsed in `youtfast-storage::sync`, output never logged); `sync::lan` broadcasts a 43-byte query on the listen port, answered on its own task by the listener's UDP socket (at most 16 answers a second, never waiting on the socket), with an HMAC-SHA-256 tag under the key over a random nonce, and replies bound to the query's nonce, so datagrams prove the key without revealing or linking it and replays answer nothing; and each snapshot's `peers` field shares the devices the sender completed exchanges with (private addresses only, at most 32; this tells other key holders your devices' private addresses), which the round contacts once more and an inbound exchange queues for the next round. Shared devices that don't answer are not retried for 10 minutes; with an address set, a device neither shares nor follows shared devices. Rounds try every candidate, eight exchanges at a time; the devices reached plus those that connected in during the round are remembered (up to 32), searches are reused for 10 minutes, and `DeviceSyncCompleted` carries one snapshot per device reached. Snapshots are capped at 64 MiB and tombstone maps at 2,000 entries each. Accounts, sessions, alert timestamps, and settings stay local. Reconfiguration cancels active exchanges and the app discards stale device-sync events using a generation independent of the YouTube session. |
| Settings | `paths::Dirs::settings`: playback, appearance and other preferences; new persisted fields need `#[serde(default)]` |
| Downloads | `paths::Dirs::downloads`: device-local restartable download queue and history (bounded to 500 records, evicting oldest Finished/Failed first and never active work), persisted through its own `SaveGate` and `App::on_exit` final save; partial files live in `<cache>/downloads/partial/<id>/` and saved thumbnails in `<data>/downloads/thumbnails/` |
| Local recommendation cache | `paths::Dirs::recommendations_cache` (`<cache>/recommendations.json`): disposable `0o600` cache of up to 64 public local recommendation candidate pages (capped at 4 MiB, fresh for 30 min, stale preview up to 24 h), written with `write_atomic_cache`; corrupt or version-mismatched files are silently ignored |
| Invalid input | Preserve invalid JSON/UTF-8 before defaults become writable; read failures or failed backups stop startup |
| Atomic writes | Durable state rejects non-regular targets and synchronizes the file and parent directory on Unix (`write_atomic`); disposable thumbnail cache entries use atomic `0o600` temp-file rename without `fsync` (`write_atomic_cache`) |
| Takeout | Parse/merge off the UI thread; subscriptions CSV uses column positions because headings are localized; history comes from `watch-history.json` |
| Import bounds | 64 MiB; 20,000 unique subscriptions; latest 1,000 unique history entries; 5,000 Watch later entries. Bounds apply during parsing. Check `App::library_revision` from the import action before merging and again before applying results. Success counts include only rows retained by the merge. |
| Library backup | Versioned JSON backup (subscriptions, history with resume positions and Watch later; never accounts, sessions or avatar URLs) and OPML 2.0 feeds for canonical YouTube channels. JSON exports must fit restore limits; both exports are written atomically off the UI thread outside managed save paths. || Image cache | One download shared by display/persistence; 4 MiB response, 4096 px per side, four million pixels; disk: 2,000 files / 128 MiB (`thumbs::is_memory_only` skips disk storage for DeArrow thumbnails) |
| Image lifetime | `images::remote` forgets undrawn images after one minute; downloads are bounded by `thumbs::DOWNLOADS`, retry with backoff, and cannot recreate forgotten retry entries |
| Kept thumbnails | `thumbs::cached` answers without waiting for a download turn |
| Display budget | `images` admits up to 48 ordinary requests at once. Repairs go first in a batch; offscreen requests lose their queue position after 150 ms of newer visible passes. `ThumbnailInterest` cancels waits for disk or download permits, for YouTube and DeArrow thumbnails alike, not active transfers. A bounded worker resizes JPEG/PNG before upload, retaining compressed bytes for larger redraws; while a larger decode runs, the smaller texture stays on screen. The 32 MiB soft budget charges compressed bytes plus full source RGBA, evicting least recently drawn entries first while protecting the latest visible pass. |
| Memory pressure | `youtfast_mpv::memory_pressure` reads Linux `MemAvailable`, Windows `GlobalMemoryStatusEx` or macOS `kern.memorystatus_vm_pressure_level`; a backend worker samples it every ten seconds into an `AtomicBool` the interface reads each frame. Pressure begins below a tenth of installed memory available (256 MiB–1 GiB) and ends once 1.5 times that is available; macOS uses the kernel's own levels. Pressure sheds offscreen images and warm playback. Missing counters keep normal limits. |
| Playlists | Filtered summaries are cached as a shared immutable slice until the listing key changes. |
| Watch details | `App::details_cache`: latest 50 videos, 30-minute lifetime |
| Closed video tab | The most recently closed video is held in memory for the current account session. Reopening follows normal resume rules. Closing discards the tab snapshot and playback context. |
| Inactive video tabs | `VideoTabs<TabSnapshot>` keeps bounded watch-page state (up to 100 comments, replies, SponsorBlock segments, scroll offset, playback position/pause/audio-only/speed) and in-memory-only signed-out direct HTTPS stream URLs (`ytdlp::StreamUrls`, never persisted or logged). Alongside the active player, `App::warm_pool` (`youtfast_logic::warm_pool::WarmPool`) lazily holds up to 2 warm `(Mpv, VideoSurface)` slots (`K = 3` total), paused with a shrunk 8 / 2 MiB demuxer budget, `time-pos`/`demuxer-cache-time` unobserved (`Mpv::set_background`, keeping discrete events such as `Event::Idle` active), and their offscreen RGBA8 framebuffer deleted on the GL thread (`VideoSurface::release_target`, keeping `RenderContext` alive so promotion redraws immediately even while paused). Older tabs evict via LRU, on memory pressure or after a 5-minute idle TTL (`stop()` + `release_if_idle`) and reload through cached stream URLs with one-shot `yt-dlp` fallback. Account and quality changes evict warm slots, and `App::on_exit` destroys every warm surface with the GL context current before dropping its `Mpv` |
| Channel metadata | `State::channel_info`: handles, counts, bio snippets and verified flags enriched in memory from InnerTube channel/search/header responses; cleared on account changes |

Local address identification waits for a 500 ms pause in sync configuration
changes; superseded generations are cancelled before starting the VPN helpers
if they are still waiting. A manual sync refreshes addresses without that delay.

```mermaid
sequenceDiagram
    participant UI as Account actions
    participant Backend as Backend session
    participant Store as Platform credential store
    participant Client as Fresh InnerTube Client
    participant YouTube as YouTube account API
    UI->>Backend: Select or sign in to an account
    Backend->>Backend: Order account writes, cancel stale loads, advance epoch
    Backend->>Store: Restore selected account's session
    Store-->>Backend: Cookies in memory only
    Backend->>Client: Validate session cookie
    Client->>YouTube: Authenticated request
    YouTube-->>Client: Accepted or rejected
    Client-->>Backend: Controlled result
    Backend-->>UI: Event carrying session epoch
    UI->>UI: Reject old private events, dismiss account menus
```

Browser sign-in uses yt-dlp's Python cookie extractor through a pipe, never a
file; cookies.txt import parses the user's chosen file. Browser sources can
include `browser:profile`; expired browser sessions can be read again on restore.
Credential-store calls use `spawn_blocking` with a timeout. Each account has
`youtube-session-<id>`; the legacy unnumbered entry migrates to account 1.
A device-local high-water mark in the library reserves each new account ID
through the library's save gate before the first keyring write. The mark is
excluded from peer sync and backups. Removal signs out the active account
first and keeps the account listed until the keyring confirms deletion.
Removal results are device-local events and apply only to pending IDs.

Cookies stay **only in the credential store and client memory**. They never
enter library/settings files, caches, logs or error messages. Authentication
failure invalidates private events from the **entire pending batch**, including
ones preceding the failure; device imports and thumbnails remain independent.

## Downloads

Device-local video downloads are opt-in (`Settings::downloads.enabled`, gated by
a one-time notice) and completely independent of signed-in accounts:

- **Signed-out extraction & privacy**: `youtfast-youtube::download` invokes
  `yt-dlp` directly without a shell, always signed out and with
  `--ignore-config`, placing the validated watch URL after `--`. Raw tool
  output, titles, video IDs, and local paths are never logged; errors are
  classified into fixed `DownloadError` variants. Merging separate streams
  (480p/720p/1080p) requires `ffmpeg` on `PATH`; without `ffmpeg` (including in
  Flatpak), only single-file 360p and audio-only formats are offered. When
  `ffmpeg` is present, `--embed-chapters` is passed automatically; with
  **Save subtitles** enabled, caption languages from `player::caption_languages`
  plus the original track are fetched (`--write-subs --write-auto-subs
  --sub-format vtt/best`), embedded with `--embed-subs` when `ffmpeg` is
  present, or captured as sidecar `.vtt` paths on `DownloadRecord::subtitles`
  otherwise.
- **Queue & shared request circuit**: `youtfast-backend::downloads` runs a
  dedicated manager task owning the FIFO queue (reorderable via
  `DownloadControl::Reorder` without affecting active jobs), active cancel
  handles, a configurable concurrency limit (1–3, default 1), an optional
  per-job bandwidth cap (`DownloadControl::SetSpeedLimit`, dividing total
  **Speed limit** across simultaneous downloads via `-r` for newly started
  jobs), and a random 2–6 s delay between job starts. Jobs acquire
  `RequestIntent::Background` permits from the process-wide `RequestGate` (only
  an explicit `RetryNow` may probe with `RequestIntent::UserInitiated`), mark
  success on the first downloading progress line, and re-queue at the front
  while pausing the circuit on `BotCheck` or `RateLimited`. Pausing and
  cancelling stop yt-dlp with every process it started (its own process group
  on Unix, `taskkill /T` on Windows), so an `ffmpeg` merge or a one-file
  build's downloader cannot keep writing. Pausing leaves `.part` files in
  `downloads_partial(id)` for resumption; cancelling deletes them. Progress events are throttled to at most four per second per job.
  `Event::Download`, `Event::DownloadTools`, and `Event::DownloadFolderPicked`
  are on `Event::current`'s account-independent allowlist.
- **Persistence & offline playback**: `downloads.json` uses `load_json`,
  `write_atomic`, and a dedicated `SaveGate` sealed by `Backend::save_downloads_final`
  during `App::on_exit`; `Dirs::export_path` rejects `downloads.json` as an
  export target. Opening a video whose finished file exists on disk loads it
  directly via `Mpv::load_direct` (`ytdl=no`, no `begin_playback` permit, no
  quality menu, attaching any recorded sidecar `DirectLoad::sub_files` via
  per-file `sub-files-append`), seeds watch-page details from saved
  `OfflineMeta` when uncached and keeps them with an offline note if
  `LoadDetails` fails, and `Command::CacheThumbnails` falls back to validated
  saved thumbnails in `Dirs::download_thumbnails()`. The download manager
  handles `Command::DeleteDownload` after stopping any active job, including
  files reported by a racing completion. The app keeps each record until its
  own success event and saves discovered paths on failure for another attempt.
  **Clear finished** confirms a fixed snapshot of finished IDs. Confirmation
  and pending deletion marks live in memory.
- **In-memory multi-select**: `youtfast-app::selection` holds ephemeral
  view-scoped selection state (`State::selection`, never persisted, cleared on
  navigation, refresh, account switch, or in-place listing mutation) supporting
  toggle, Shift+click range, select-all, and bulk **Download** (routed through
  the 200-cap `DownloadAll` confirmation), **Add to queue**, and **Watch later**
  actions across video listings.

## Casting

```mermaid
flowchart LR
    Action[Explicit cast action] --> Worker[Lazy serialized worker]
    Worker --> Cast[Cast v2 channel: opens YouTube, volume]
    Cast --> Chromecast[Google Cast TV]
    Worker --> DIAL[DIAL discovery + app lifecycle]
    DIAL --> TV[Selected local TV]
    Worker --> Lounge[YouTube Lounge transport]
    Lounge --> Linked[Paired YouTube on TV screen]
    Hint[Samsung AirPlay advert] -. Discovery hint only .-> DIAL
```

A start or a disconnect replaces whatever the worker is doing, and each start has
a number, so that an answer to an earlier try is never taken for this one. The
local log gets the stage of a start and its time in fixed words (`connect::note`,
`diagnostics::controlled`), never a name, address or identifier. The tests in
`scenarios.rs` run the worker against a stand-in TV (`castv2/stand_in.rs`).

The worker is outside the interface and InnerTube session runtime. Discovery
alone never starts playback, and an AirPlay advert never authorizes AirPlay
transport. Google Cast and DIAL only open YouTube on the TV and learn its screen
identifier; the Lounge API plays and steers the videos for all of them. Lounge
tokens live only in the worker. The screen identifier and name of a TV linked
with a code are kept in the settings (`linked_tvs`); account cookies, TV
addresses and transport errors are not persisted.

While a session exists, `App::shown_status` gives the views, media keys and
picture-in-picture the TV's status in place of mpv's, `App::cast_steers` turns
the player's own actions into TV commands, and `open_video` sends the video to
the TV without resolving a stream. When the session ends, its position returns
to the library and to the local player, paused.

`App::casting` is true from the choice of a TV on. `App::settle_local` then holds
the player (`Mpv::hold`): every load and every request to play stays paused inside
`youtfast-mpv`, so no path in the app can make a sound by forgetting to ask. Once
the TV has the video, `App::unload_local` stops the player, and nothing is
decoded or downloaded. `Mpv::let_go` then does what was asked for last: the video
goes on after a start that failed or was cancelled, and stays paused after a TV
that played.

A start without videos joins the TV (`connect::join`): nothing is opened, and the
first news of the TV makes the app follow its video. `App::joins` decides when that
happens. `Session::ours` tells whether the video came from here; closing the mini
player then sends `Request::End`, which runs beside the worker's other requests,
connects anew if need be and checks that the TV stopped.

The lock screen, sleep and a hidden window never change what the TV does. COSMIC's
lock screen sends an MPRIS `Pause` to every player without an album, which it takes
for a video nobody sees, so `now_playing` publishes the TV's name as the album while
casting; any `Pause` that does arrive is somebody's own and goes to the TV. After a
sleep (`cast::State::after_sleep`) the worker drops its connections and asks the TV
what it plays (`Request::Refresh`).

## Desktop and view conventions

```mermaid
flowchart LR
    subgraph Desktop[Desktop Environment / OS]
        CLI[Second CLI instance]
        MPRIS[Media keys / MPRIS]
        ThemeEvents[System theme / file event]
        SysFonts[System font directories]
        GH[GitHub Releases API]
    end
    subgraph Services[youtfast-desktop & appearance]
        Instance[Single-instance server]
        NowPlaying[now_playing MPRIS adapter]
        ThemeWatcher[fastframe_theme / palette]
        FontWorker[SystemFonts background worker]
        Updater[Release updater]
    end
    subgraph App[youtfast-app & youtfast-ui]
        Actions[App action queue]
        State[App state & egui views]
    end
    CLI -->|show / open URL| Instance
    Instance --> Actions
    MPRIS -->|Playback / Volume / Seek| NowPlaying
    NowPlaying --> Actions
    ThemeEvents --> ThemeWatcher
    ThemeWatcher --> State
    SysFonts --> FontWorker
    FontWorker -->|Discovered font bytes| State
    GH --> Updater
    Updater -->|Update notice / install| Actions
    Actions --> State
```

| Area | Architectural boundary |
|---|---|
| Single instance | `desktop::instance` accepts `show`, `open <text>`, `reload-themes`; the handler queues, `App` drains; a second process exits |
| Theme | `Settings::palette` resolves cached palettes or the active `InterfaceStyle`'s built-in palette (`Cupertino`, `LiquidGlass`, `Cinema`, `WarmStudio`, `Adwaita`, `Fluent`, `Industrial`, `Technical`, `Tactile`, `MaterialTonal`, `Paper`, `Classic`) with `Palette::with_tonal_elevation` applied when set; `theme::apply_style` applies palette, corner radii, shadows (`sharp_borders` vs soft glow) and animation timings; `fastframe_theme::Transition` reveals changes; filesystem notifications and `contrib/omarchy/youtfast-theme` trigger reload |
| Appearance transition | Saved preferences can change while the transition captures the old frame. Widgets, view layout and the PiP snapshot keep using the applied style and palette until both switch together. |
| Fonts | `SystemFonts` discovers fonts off-thread; `App` installs them when ready. Linux uses `fc-match` per weight and `fc-list :lang=en`; missing families fall back to Inter and set `face_missing` |
| Font memory | Loaded face bytes are shared for the process lifetime; tests/demo may use synchronous `theme::install_fonts` |
| Character coverage | `coverage` puts the bundled monochrome Noto Emoji right behind the interface face, a 14-glyph OpenMoji subset for Unicode 16/17 (`tools/emoji_supplement.py`) after Noto, and the bundled Noto fallback (`tools/fonts.py`) last in every family, to cover emoji through Unicode 17, "small caps", styled letters, symbols and common kaomoji without relying on installed fonts for those glyphs; `App::new` adds fastframe-emoji's plugin, which paints the platform's colour emoji over the monochrome glyphs (not in the demo) |
| Media controls | `now_playing` maps desktop commands to `Action`; Linux uses MPRIS; `SeekBy` uses seconds and `SetVolume` uses percentages |
| Notifications | Popup and full page share a visit snapshot and mark-seen action; new arrivals join the open snapshot; `logic::alerts` compares seen/notified stamps, backend schedules checks and off-thread notifications |
| Local recommendations | `logic::recommend` blends history-related videos with optional signed-out topic searches (preset chips and opted-in custom terms) when account recommendations are unavailable or overridden |
| Rich text | `widgets` uses glyph logical rectangles for links; `Action::OpenUrl` enforces scheme restrictions; eframe's `links` feature is required |
| Idle rendering | `hover_fade` / `press_fade` request frames only during animation, using the style's `animation_time` |
| Shared page layout | Settings and Account use the same centered column/cards; index position and scroll selection remain view state in egui memory |
| Keyboard input | The shell routes keys before layout. Editors retain Escape through focus loss, and grids use the preceding frame’s column count and group boundaries. The detached viewport reads mute and volume from the PiP snapshot and queues actions through the bridge. |
| Command palette | `ui::palette` (`Ctrl+K` / `Cmd+K`) fuzzy-matches in-memory commands without network requests. When nothing matches, only an explicit search button or Ctrl/Cmd+Enter submits the query to YouTube. Command key events are reserved before drawing the background, then applied to the matching items after the palette editor processes its text input. |
| Updater | GitHub Releases → install-method detection (`LinuxNative`, `ArchPacman`, `WindowsSetup`, `WindowsPortable`, `MacosBundle`, `Flatpak`) → validated redirects, retries, SHA-256 check against `checksums.txt`, and pre-swap binary/package verification → atomic install (or Windows post-exit apply) and one-click restart; unattended minor/patch updates apply only when non-interactive |
| Offline demo | `demo` has no backend, keyring, user files, network, media controls or single-instance channel |
| Desktop icons | `tools/icons.py` generates Windows/macOS icons from SVG; Windows `build.rs` invokes windres directly, including MSVC-host/GNU-target runners. The window icon reuses the 24 and 128 px PNGs stored in `packaging/icons/youtfast.ico` |

`watch::heights` shares up to 2,048 measured heights between comments and
replies. A width or content-signature change invalidates the measurement.
New rows evict the oldest entry unless it was used in the current egui pass;
long lists then lay out uncached rows without evicting the whole working set.

Watch layout belongs to `ui::watch` / `ui::player`: aspect-aware inline video,
theater mode, live controls, chapters, segment overlays and Up next. See
[DESIGN.md](../DESIGN.md) for layout rules and the [user guide](user-guide.md)
for controls and modes.

## Building and testing

Use [the contributor checks](../CONTRIBUTING.md#checks) for the workspace.
For one crate: `cargo test -p <crate>` builds only that crate and its dependencies.

`python3 tools/guardrails.py` requires Python 3.11+ and Cargo, not a native
build. It checks manifest inheritance, direct dependency sources and roles,
unsafe exceptions, HTTP and log handling, persistence, caches, frame hot paths,
UI translations and the link between documented YouTube changes and tests.
Source checks recognize specific Rust patterns, not runtime behavior: keep
behavioral tests, privacy review and frame measurements. Warnings request review
but do not fail the command. Rust files over 800 physical lines get a warning;
over 1,500 requires splitting. The same limits apply to production code and
tests. Keep large test groups in separate files under the feature they cover.

- Response formats: `cargo test -p youtfast-youtube --test youtube_api`.
- Live public API: `cargo test -p youtfast-youtube --test youtube_api -- --ignored`.
  Signed-in flows need explicit interactive verification, not a saved session fixture.
- Frame cost: `cargo test --release -p youtfast-ui --lib frame_cost -- --ignored --nocapture --test-threads=1`.
