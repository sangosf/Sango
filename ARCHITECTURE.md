# Architecture

Sango has one host, the desktop app, over the library, lobby, session
drivers, and match engine; it owns threads and native devices. Upstream
Tango also had a browser host (`tango-lite-web`); Sango removed it and,
later, the wasm32 branches the shared crates kept for it.

## Crates

| Crate | What it owns |
| --- | --- |
| `sango` | The desktop app: the iced shell, tabs and screens, config, sessions, replay export, spectate links, Discord presence. Also the self-updater for GitHub releases (`updater::AVAILABLE` says whether a build has it). |
| `sango-library` | The user's library and shared settings: game registry, ROM, save, Mod and replay scanners, the catalog, loadout preparation, the Mods and Patches catalog, stats cache. Storage and HTTP go through its `Storage` and `Http` traits. |
| `sango-mods` | The Mods and Patches format: the `sango.toml` manifest, rebuilding a DS cartridge by file name, BPS diffs, and the conflict check that allows one Mod plus any Patches. Pure data in, ROM image out. |
| `sango-lobby` | The netplay lobby state machine: connecting, settings exchange, the ready handshake, and the handoff into a match. |
| `sango-net` | The per-peer transport: control and in-match data channels, WebRTC adapters, direct play by address over WebRTC with no signaling server (`direct_rtc`), reconnect, time sync, and the Debug network-conditions tester. |
| `sango-net-protocol` | The wire protocol: packet codecs, determinism-critical derivations and compatibility facts. Pure codecs. |
| `sango-platform` | Small tokio helpers the network and session crates share: spawning, sleeping, deadlines, fixed-period ticks. |
| `sango-session` | UI-free emulator sessions: single-player, training, live PvP and replay playback drivers, the audio stream, recording and stats sinks. |
| `sango-match` | The engine-neutral match seam: `Link`, `Console` and `Backend`, the rollback loop, replay playback and seeking, telemetry, audio, state hashing, spectator hiding rules. See [the match-engine guide](crates/sango-match/ARCHITECTURE.md). |
| `sango-backend-melonds` | The melonDS backend: two emulated DSes over emulated local wireless, a solo DS, and the game-facing `Backend`. |
| `sango-replay` | The replay file format: the container (header, metadata, RNG seed, SRAM) and the per-tick input stream. |
| `sango-replay-renderer` | Replay video export: re-simulates a recording and feeds frames and sound to `encoder-facade`. |
| `sango-spectate` | Live spectating over the relay: `Streamer` uploads a match (header, confirmed inputs, snapshots), `watch` follows one. |
| `sango-ui` | The game-agnostic iced look shared by the app and the save editor: widgets, style, animation, the Copied! flash. |
| `sango-gamesupport` | The `Game` and `Family` types every game registers, and the `SaveEditor` embedding API. |
| `sango-common-data` | The headless save and ROM traits (`save::Save`, `rom::Assets`), staged edits, NDS image helpers, LZ77. |
| `sango-common-editor` | The shared save editor shell and the components the per-game editors use. |
| `sango-sf3` | Star Force 3's registration: netplay priming into a Wave Battle on melonDS, spectator hiding, save templates. |
| `sango-sf3-data` | Star Force 3 save and ROM parsing: the flash container, folders, the card list, the legit-save checks, ROM tables. |
| `sango-sf3-editor` | Star Force 3's save editor tabs: Overview, Folder, Abilities, Noise Cards, Brothers, Purpose Card, White Cards, Brother Folders, Miscellaneous. |

Every Rust crate lives in `crates/<crate>/` and is listed in the root
`Cargo.toml`'s `members`. The game crates (the two common crates and the
three SF3 crates) and `sango-backend-melonds` are left out of
`default-members`, so a plain root build skips them.

Two servers live in this repository but are not Cargo crates. Each has
its own README:

- `servers/sango-matchmaking-server/`: a Cloudflare Worker in TypeScript. It pairs
  two players by link code, passes the WebRTC setup between them, and
  hands out TURN credentials.
- `servers/sango-spectate-server/`: the live spectating relay, in Node.js
  (`server.mjs`). It takes both players' uploads, serves viewers and the
  public list of live matches, and serves the spectate and play web pages.

## Where is feature X

Files are listed in the order the data flows, from the tab to the engine.

| Feature | Start here |
| --- | --- |
| Replays: list, playback, stats, video export | `crates/sango/src/tabs/replays/`, `crates/sango/src/app/replay.rs`, `crates/sango-library/src/replays.rs`, `crates/sango-session/src/replay/`, `crates/sango-replay-renderer/src/lib.rs` |
| Spectating | `crates/sango/src/tabs/spectate.rs`, `crates/sango/src/app/spectate.rs`, `crates/sango-session/src/pvp/snapshots.rs`, `crates/sango-spectate/src/lib.rs` (streaming) and `watch.rs` (watching), `servers/sango-spectate-server/server.mjs` |
| Spectator hiding | `crates/sango-match/src/spectator.rs` (the rules), `crates/sango-sf3/src/spectator/` (what SF3 hides) |
| Mods and Patches | `crates/sango/src/tabs/patches.rs`, `crates/sango/src/tabs/play/loadout_strip.rs` (the Play tab pickers), `crates/sango-library/src/mods.rs`, `crates/sango-library/src/download.rs`, `crates/sango-mods/src/manifest.rs`, `crates/sango-mods/src/apply.rs` |
| The SF3 save editor | `crates/sango-sf3-editor/src/lib.rs` (the tabs), `crates/sango-common-editor/src/editor/` (the shell), `crates/sango-sf3-data/src/edit.rs`, `crates/sango-sf3-data/src/save/`, `crates/sango-library/src/loadout/resolve.rs` (`Resolver::preview`) |
| The screens editor | `crates/sango/src/tabs/settings/graphics.rs`, `crates/sango/src/ui/layout_editor/` (the editor: its canvas, drags, pickers and options bar), `crates/sango/src/ui/screen_layout/` (the DS screen geometry the editor, the game view and export share), `crates/sango/src/platform/video/ds_layout/` (melonDS's screen layout and touch mapping, Sango's Custom layout, the stacked panes and the picture-in-picture) |
| Netplay matches | `crates/sango/src/tabs/play/lobby.rs`, `crates/sango/src/app/lobby.rs`, `crates/sango-lobby/src/state.rs`, `servers/sango-matchmaking-server/src/index.ts`, `crates/sango-session/src/pvp/driver.rs`, `crates/sango-match/src/engine.rs`, `crates/sango-sf3/src/pvp/` (`engine.rs` and `rules.rs` the sim versions, `priming/` the walk and the input feed) |
| Settings and `config.json` | `crates/sango/src/tabs/settings/`, `crates/sango/src/app/settings.rs`, `crates/sango/src/config/`, `crates/sango-library/src/config.rs` |
| ROM and save scanning, first launch | `crates/sango/src/tabs/welcome.rs`, `crates/sango/src/app/library.rs`, `crates/sango-library/src/rom.rs`, `crates/sango-library/src/save.rs` |

## Dependencies

Arrows point from a consumer to the layer it uses. The desktop exports
video with `sango-replay-renderer` (through `crates/sango/src/replay_render.rs`),
which re-simulates a replay from its engine replay configuration and emits
video through `encoder-facade`. The library depends on
`sango-net-protocol` only for the wire game info and settings it reads and
builds, and the `compat::Facts` it returns to hosts. The host builds the
lobby's `Settings` from `sango-net-protocol` directly. It uses `sango-net`
only for the Debug network-conditions tester (`sango_net::netsim`): the
lobby and the session drive the transport. The diagram leaves out the
desktop's direct uses of `sango-net`, `sango-match`, `sango-replay` and
`sango-gamesupport`.

```mermaid
flowchart TD
    Desktop[sango: desktop app] --> Library[sango-library]
    Desktop --> Lobby[sango-lobby]
    Desktop --> Session[sango-session]
    Desktop --> Spectate[sango-spectate]
    Desktop --> Renderer[sango-replay-renderer]
    Desktop --> Protocol[sango-net-protocol]
    Desktop --> UI[sango-ui]
    Lobby --> Net[sango-net]
    Session --> Net
    Net --> Protocol
    Net --> Platform[sango-platform]
    Lobby --> Platform
    Lobby --> Protocol
    Session --> Platform
    Session --> Match[sango-match]
    Session --> Protocol
    Session --> Replay[sango-replay]
    Spectate --> Replay
    Renderer --> Match
    Library --> Protocol
    Library --> Mods[sango-mods]
    Library --> Replay
    Library --> Model[headless save models and validation]
    Library --> Games[per-game registrations]
    Games --> Backends[melonDS backend]
    Backends --> Match
```

| Layer | Owns | Does not own |
| --- | --- | --- |
| Desktop app | Screens, input mapping, host preferences (appearance, window, audio, netplay knobs), devices, scheduling, application effects | Rollback or game-specific binary layouts |
| Library | Game registry, catalogs, the Mods and Patches catalog and applying a stack to a ROM, shared settings (paths, endpoints, mod lists, selection memory), selection policy, save-file operations, loadout preparation, stats cache | Emulation and session lifetime |
| Mods | The package format, rebuilding a cartridge, the stacking rules | Filesystem, network, game support |
| Lobby | Connection negotiation, readiness, committed settings/save exchange | Game registry, catalogs, emulation |
| Net / platform | Transport, reconnect, shared spawning and timers | Library, game backends, UI |
| Session | Portable drivers, audio streams, netplay supervision, session controls, priming status, frame-delay rules | Filesystem, UI toolkit, output devices, desktop worker threads |
| Match | Backend contracts, rollback coordination, telemetry, replay seeking and analysis, multi-screen arrangement geometry (`screens`) | Network connections, frontend pacing, storage paths |
| Backend | Console emulation and linked-console operations | Application UI and library scans |
| Per-game support | Registration and game-specific engine hooks | Frontend orchestration |

`sango-common-data::model` owns save preparation, staged edits,
ROM overrides, and checksum-correct session snapshots. Per-game `-data`
crates own layouts, assets, custom edits, and structured validation findings.
`-editor` crates render these models and format findings as warnings. These remain separate because headless
consumers (tests, examples, tools) need parsing and emulation without the desktop UI.

## Game registration and features

`crates/sango-library/src/game.rs` contains the one registration list. Each entry
names its core families and editor. `FAMILIES`, `GAMES`, lookup, localization,
and optional editor lookup derive from that list.

`Game` and `Family` are independent of UI features. The library's `ui`
feature enables each selected game's editor through Cargo's weak dependency
forwarding (`dependency?/ui`). Enabling UI alone adds no games. The
desktop's `gamesupport-*` flags forward to the library, and it also enables
the library's `ui` feature.

## Desktop message flow

`main.rs` connects iced to `app::App`. `app/message.rs` defines the messages,
and `app/dispatch.rs` routes them and updates screen transitions. A tab
updates its local UI state and returns an effect when an action needs
application resources. The corresponding app feature module performs it.
Tabs do no I/O: a replay's save previews, for instance, load off the UI
thread from the replays tab's `LoadPreview` effect. The session screen
follows the same rule (see [Session ownership](#session-ownership)).
`window.rs` holds the offered resolutions and the minimum size; `main.rs`
restores the saved geometry within the largest surface the GPU device
accepts, and `app/dispatch.rs` caps and persists it as the window changes.
`app/view.rs` renders the shell.
`main.rs` only boots iced (fonts, window geometry) after deciding whether
this process is the crash supervisor: `platform/crash/supervisor.rs` owns
log rotation and the out-of-process minidump server, and
`platform/crash/client.rs` installs the child's panic hook and native crash
handler, which does no allocation or stderr I/O.

| Task | Implementation |
| --- | --- |
| Selection changes, save-operation effects, single-player/training launch | `app/play.rs` |
| Playback, queue, statistics, replay save previews, export requests | `app/replay.rs` |
| Export thread and progress stream | `replay_render.rs` |
| Download lifetime, cancellation, stale-result rejection | `app/downloads.rs` |
| Mods and Patches tab effects and package installs | `app/patches.rs` |
| Spectate list, joining a live match by list, link or code | `app/spectate.rs` |
| A Mod's README and changelog popup | `app/package_notes.rs` |
| Pop-out game windows | `app/game_window.rs` |
| Deferred playback, queue transitions, analysis job ownership | `app/replay_controller.rs` |
| Scan completion and selected-save reconstruction | `app/library.rs` |
| Lobby settings, compatibility, PvP handoff | `app/lobby.rs` |
| Session effects: preference writes, clip export, watching replays | `app/sessions.rs` |
| Settings effects (data folder, updater) and welcome screen effects | `app/settings.rs` |
| Clipboard, file manager, external links, window events, Discord | `app/desktop.rs` |

`sango_library::config::Config` holds only the library's settings: the data
and cache paths, the matchmaking and spectating endpoints, the mod lists
(`mod_list`, `main_mod_list`), and the selection memory (last game and
family, save per family and per version, Mod and Patches stack per version,
the file picked in a multi-file save, match type per family, favorite
patches). `crates/sango/src/config/` owns every other setting,
including nickname, language, and frame delay (clamped on load), and
`flatten`s the library struct into it. `config.json` stays one flat object with the
keys the single-struct config wrote; tests there pin its key set and round trip.

The loadout strip (`tabs/play/loadout_strip.rs`) and `tabs/play/save_manage.rs`
hold only pickers, form state, and views. What a pick does, and every
save-file rule, is library code (see [Loadout preparation](#loadout-preparation)).

The app coordinates these features because they share the selected save,
library, configuration, and one active session. Download and replay controllers
own their workflow state. Feature handlers coordinate their results with
screens and the active session, using the existing iced message flow.

## Session ownership

1. A launcher resolves ROMs, saves, and the Mod and Patches stack, constructs a portable
   session, and starts its desktop workers.
2. It returns a `Launch` containing the runtime and its presentation data.
   While an asynchronous PvP launch is pending, the lobby stays visible.
3. `State::install` closes the old runtime, resets transient UI state,
   connects audio, and gives the new frame subscription a fresh identity.
4. `RunningSession` owns the session, audio, save backup, and worker handles.
   On drop it requests close, flushes the save, releases audio, drops the
   session to cancel drivers, and joins the workers.

`session::State::update` applies a session message and returns an optional
`session::update::Effect`, like a tab. `session/update/{pvp,replay,training}`
hold the controls: what each message does to the live session and the
presentation state it acts on (the PvP setup drawers and telemetry history,
the replay scrub bar). `session/results.rs` cooks a finished match into the
results card, and `stylus.rs` folds pointer events into a DS touch.
`session/view` only renders: `frame.rs` presents the frames,
`hud.rs` the floating chrome every kind shares, `priming.rs` the priming
notice, and one module per session kind composes them. The App performs the
effects: it persists preferences the session changed (frame delay, pane
widths, opponent view, replay input display, custom-screen speedup), starts
or cancels clip exports, watches replays, and skips to the next queued one.
Closing a session resets its presentation to the defaults in one step; only
the install counter, the frame revisions, and the results card survive.

The desktop places the DS screens and maps the stylus through
`crates/sango/src/platform/video/ds_layout/`, a port of melonDS 1.1's screen
layout (`setup`, `Layout::touch`). The video exporter re-packs each seat
with `sango-match::screens::Arrangement::STACKED`, in place.

A playback session that should double as its replay's analysis is built with
`want_stats`; the desktop's prefetch thread reports the fold through its own
`PrefetchStatsFeed` channel. Single-player, training, and replay share the
session crate's `local::Pacing` speed dial (replay layers its transport
preset and custom-screen speedup on top), and training and replay share its
`local::Surfaces` display. Every session derives its native frame rate from
its game.

Single-player save write-back is decided by
`sango-session::singleplayer::SaveWriteback`: it refuses a cart image that
does not parse as a save, keeps the file's tail, and skips unchanged images.
The desktop's `SaveBackup` (`crates/sango/src/session/runtime.rs`) schedules the
checks and performs the write.

That same teardown handles an abandoned lobby handoff, an error after only
some replay workers started, replacement, explicit close, and application
state destruction. A pending launch never binds the output device.
Post-match results survive session close so watching their replay can return
to the results screen.

## Netplay

`sango-lobby` depends on `sango-net` and `sango-platform`, independently of
library catalogs and emulator backends. The host resolves compatibility
facts (whether it has the peer's ROM, matching compatibility tags, a
matching Mod and Patches stack, and a package it still has to download) with
`sango-library::Catalog::compatibility_facts`. The fact type,
`sango-net-protocol::compat::Facts`, sits below both crates, so the library
returns it and the lobby consumes it unchanged.

After every lobby report and every local change, the host calls
`State::reconcile`, passing their Settings builder and fact resolver. It
resends Settings with deduplication, withdraws readiness when the verdict is
not Compatible, and returns the Mod or Patch package (name and version)
the host should fetch from the mod list.
`State::apply_default_match_type` and `State::pick_match_type` hold the
match-type policy. Hosts supply the per-family memory from the config's
`last_match_type_per_family` and record each pick there.

`sango_lobby::LinkIdent::parse` turns what the user typed into a
matchmaking code or a `/host`/`/connect` direct role.
`sango-net::open_channels` performs every bring-up: signaling rendezvous or
direct host/connect, channel bundling (including which side offered, and
whether ICE settled on a relay), and version negotiation. It is used by
the lobby's `connect`/`connect_direct` and by `Link::reconnect`. Its typed
`ConnectError` maps into `sango_lobby::Error`, a thiserror enum whose variants
name each failure. Hosts map them to localized text; variants without their
own text use their `Display` in the generic failure template.

A ready handshake yields `sango-net::handoff::PreMatchData`: cloneable
`MatchTerms` plus separately owned live `LinkParts`. `State::take_pre_match`
hands it over with a `HandoffTicket`, and the host settles its session build
with `State::complete_handoff`: a build for a lobby the user has since left
is dropped, a failure parks in the lobby's status line, and a success clears
the lobby for the match. Preparation consumes the
committed settings and saves; it does not need a network connection. Hosts
build each `sango-session::pvp::Seat` (game, patched ROM, SRAM image) from
the library's `ResolvedLoadout`, whose `match_sram` is the parsed save dumped
in the game's own layout; the session never parses a save.
`sango-session::pvp::PvpSession::new` attaches the prepared seats to the
live link.
Disable the session crate's default `netplay` feature for offline drivers.

- `pvp/driver.rs` boots the pair, advances rollback, publishes frames,
  records confirmed inputs, and finalizes the recording.
- `pvp/supervisor.rs` receives network input, watches the connection,
  reconnects, and announces orderly shutdown.
- `pvp/recording.rs` builds metadata and opens the host's replay store.
- `pvp/session.rs` and `pvp/readouts.rs` expose controls and status,
  `pvp/state.rs` the shared state, `pvp/frame_delay.rs` the Frame Delay
  rules.
- `pvp/setup.rs` assembles the session (`PvpSession::new`): shared state,
  transport, drivers and recording.
- `pvp/arrival.rs` tells a late input from a stalled link.
- `pvp/snapshots.rs` holds the spectator snapshot buffer (`SnapshotBytes`,
  reused between copies) and its zstd compressor; the drive loop copies the
  settled state into it.
- `pvp/netlog.rs` writes the per-match netplay log.

`sango-session::Priming` (from `dyn Session::priming`) reports where a
session stands on its priming walk, for the host's notices.
`pvp::clamp_frame_delay` and `pvp::initial_frame_delay` are the frame-delay rules.

The host must call `Drive::finish` when a driver ends, so recordings receive
their final marker. The desktop's runtime loop does this.
Completed match stats go to an optional host-supplied `StatsSink`. Replay
analysis returns stats to its host too. `sango-library::stats` handles cache
paths, encoding, and atomic writes through `Storage`; sessions never open
cache files. The desktop supplies both recording and stats adapters.

Simulation details and invariants are in
[the match-engine guide](crates/sango-match/ARCHITECTURE.md).

## Loadout preparation

`sango-library::Catalog` bundles the ROM, save, and replay scanners, and its
rescans also read the Mods and Patches (`mods::scan`, from `Listings::mods`).
The host rescans through it (`Catalog::list`, then `rescan`, `rescan_library`,
or `rescan_replays`), and build preparation inputs with `Catalog::resolver`,
`Catalog::open_replay`, and `Catalog::compatibility_facts` rather than
assembling them by hand.

`sango-library::loadout::Selection` is the one selection policy. It holds the
family, game, save, and Mod and Patches stack, and changes only through its
pick methods, which keep them consistent with each other and the catalog. It
restores from and persists to the config's per-family and per-version save
memory and its per-version Mod and Patches memory. The desktop's pickers drive it; `reconcile` drops
picks a rescan retired.

`sango-library::save` owns save-file operations over `Storage`: template
lookup (the game's bundled templates), creation, duplication,
renaming, deletion, name sanitizing and disambiguation, and game detection.
Hosts only format labels.

The host uses `sango-library::loadout::Resolver` for single-player, training,
and live matches, and for save-editor previews. It resolves the exact game
and Mod and Patches stack, parses either the
saved file or an explicitly supplied snapshot, derives patched assets, and
returns structured validation findings without creating an editor or emulator.
Match preparation checks both committed simulation versions. A missing or
clashing Mod or Patch fails the launch rather than silently running the
clean ROM. Scanner guards
are released before patch I/O and asset preparation.

`Resolver::preview` prepares a save for the editor best-effort: a Mod and
Patches stack that fails to apply (not installed, or clashing) previews the
clean ROM instead. `Resolver::preview_replay_seat`
does the same for one seat of a recording, after checking its simulation
version. The desktop's `selection.rs` only attaches the editor.

The editor's mutable save is separate from its session snapshot. Snapshotting
repairs checksums on a clone and never writes a save file. UI warning formatters
consume headless findings; they do not decide legality.

## Replay preparation

A replay stores inputs, so viewing, analyzing, or exporting it runs the game
again. A recording on disk is opened with
`sango-library::Catalog::open_replay` (`replays::open`), which reads and
decodes it through `Storage`. A live spectated match has no file: it is
resolved from its header's metadata with `Catalog::resolve_replay`. Both
resolve ROMs with `replays::resolve_roms` to:

1. Resolve both recorded seats against the game registry.
2. Check each recorded simulation version against its backend.
3. Refuse a seat that ran a Tango patch, then load the clean scanned ROM
   and apply the exact recorded Mod and Patches versions.
4. Return games and ROM bytes in absolute player order.

The recording's local-player index changes perspective, never seat order.
`sango-session::replay::EngineReplay` then validates the recording and builds
the engine configuration that playback, analysis, and export share.
Missing patches and incompatible simulations fail before emulation starts.
`rom::load` is also used for ordinary session launches. It releases the
scanner lock before patch I/O and leaves the clean cached ROM unchanged.

Storage and HTTP go through the library traits, whose adapters use the
filesystem and reqwest. Save-editor previews (`Resolver::preview`) can
intentionally recover from a missing Mod or Patch; simulation input
preparation cannot.

## Mods and Patches

`sango-mods` defines a package: its `sango.toml` manifest, the files it
replaces or edits by name in the DS cartridge, and the stacking rules: at
most one Mod, loaded first, then Patches in priority order
(`apply::order`), with `footprint.rs` deciding when two packages' changes
clash. `apply::build` turns a clean
ROM and a stack into the image a match plays. `crates/sango-library/src/mods.rs`
lists the packages (built-ins, Sango's main mod list, the player's mod list,
loose `.sangomod` files and the ones the installer ships) and applies a
chosen stack. `download.rs` fetches a package from a mod list and checks it,
and `mod_maker.rs` packs a package from edited ROMs. The desktop shows them
in `tabs/patches.rs`, `tabs/make_patch.rs` and the Play tab's pickers.

## Spectating

A live match streams to the spectating relay (`sango-spectate-server`).
`sango-session::pvp` hands confirmed inputs and settled snapshots
(`pvp/snapshots.rs`) to a host-supplied spectate sink, and the desktop
uploads them with `sango_spectate::Streamer`. A viewer follows the match
with `sango_spectate::watch` and plays it as a live replay
(`session::launch::build_live_playback`). What a viewer may see of each
player's screens is `crates/sango-match/src/spectator.rs` plus each game's rules
(`crates/sango-sf3/src/spectator/`). Hiding works on the viewer's
display and sound only, so the viewer's emulation stays the match's.

## Boundary checks

`tools/check_workspace.py --resolved` checks the allowed direct crate edges
of every shared layer and the resolved headless Cargo graphs. It also rejects
direct filesystem use in session code, except the diagnostics logs it names
in `DIAGNOSTIC_LOGS`. Arguments after `--` go to `cargo tree`, for the
`--config patch...` keys a local build uses. CI exercises offline
sessions, the standalone lobby/transport, and headless save preparation.
