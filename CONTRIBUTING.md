# Working on Sango

## Checks

Run these from the repository root. Python 3.11+ is needed only for the
workspace convention check. Use the checked-in `Cargo.lock`; avoid
updating dependencies as part of unrelated changes.

```sh
python3 tools/check_workspace.py --resolved
cargo fmt --all -- --check
cargo check --locked --bin sango --all-features
```

A local build that patches in local copies of melonds-rs, melonds-rollback
and getgud (kept in `../ref/`, beside the repository) passes the same
`--config patch...` keys to the resolved check after `--`:
`python3 tools/check_workspace.py --resolved -- --config ...`.

The core crates can be tested without default features or a ROM:

```sh
cargo test --locked --no-default-features \
  -p sango-library -p sango-match -p sango-net-protocol \
  -p sango-replay -p sango-common-data
cargo test --locked --no-default-features --lib -p sango-session
cargo test --locked --lib -p sango-lobby -p sango-net
```

Exercise a registered game, the Mods and Patches catalog and package
downloads, the session drivers, and the save editor together:

```sh
cargo test --locked --lib -p sango-library \
  --features sango-library/gamesupport-sf3 \
  -p sango-session -p sango-common-editor
cargo test --locked --lib -p sango-library \
  --features sango-library/ui,sango-library/gamesupport-sf3
```

The first command deliberately combines headless SF3 registrations with
an editor consumer. `Game` and `Family` have the same shape regardless of
UI features, so Cargo feature unification must not break this combination.
The second checks the library's optional game-to-editor registration.

For wider coverage, including every game, use:

```sh
cargo test --locked --workspace --all-features --lib
cargo test --locked --bin sango --all-features
```

Library tests, the Mods and Patches download tests included, run over the
in-memory `test_support::Memory` storage and a stub `Http`: no server and no
temporary folders. Only tests that require SF3's registry entries are gated
by `gamesupport-sf3`.

The two servers in `servers/` are npm projects outside the Cargo workspace.
Check them from their folders with `npm test` (and `npm run typecheck` in
`servers/sango-matchmaking-server`); see each folder's README.md.

The `checks` workflow runs formatting, workspace conventions, an unused
dependency audit (`cargo machete`), the resolved boundary check, and the
core library, session, editor, lobby and net test suites for pull requests
and pushes to `main`. It does not test the desktop binary.
The `ci` workflow builds platform checks on `main` to warm release caches.
`release` runs on `v*.*.*` tags: it makes a draft GitHub release and builds
the Windows, macOS and Linux packages.

## Ownership and boundaries

[ARCHITECTURE.md](ARCHITECTURE.md) maps dependencies and the main flows.

Keep game-specific offsets, save formats, and ROM assets in the game's
`-data` crate. Keep emulator hooks and registrations in its aggregator
crate, and editor presentation in its `-editor` crate. The library registry
connects families to editors through its optional `ui` feature. Its weak
feature forwarding enables editors only for games already selected.

`sango-match` defines backend-independent simulation contracts.
`sango-session` exposes drivers advanced by the host; the desktop's
threads supply the pacing. Session code uses `sango-platform` for its
waits. Transport lives in `sango-net`; the lobby
must not depend on library catalogs, sessions, or game backends. Offline
sessions must build with `--no-default-features` without transport code.
Hosts supply recording and stats sinks; session code must not write saves,
replays or stats itself. Only the diagnostics logs named in
`DIAGNOSTIC_LOGS` in `tools/check_workspace.py` write to the logs folder
directly.

The engine interfaces report tick and audio sample rates as
`num_rational::Ratio<u32>`. Keep those ratios exact through replay export;
use `num_traits::ToPrimitive` when pacing or resampling needs a float.

`sango-library` accesses storage and HTTP through its `Storage` and
`Http` traits (adapters `StdStorage` and `ReqwestHttp`). Shared code must
not bypass these adapters with direct filesystem or networking calls.

Within the larger modules:

- `crates/sango/src/app/` owns state (`state.rs`), initialization (`startup.rs`),
  and subscriptions (`screens.rs`).
  `message.rs` defines messages and destinations; `dispatch.rs` routes
  messages and tracks screen transitions. Feature modules (`play`,
  `replay`, `spectate`, `patches` (the Mods and Patches tab and package
  downloads), `settings`, `library`, `lobby`, `sessions`, `game_window`,
  `package_notes`) keep handlers with their effects and helpers. `desktop.rs` owns OS actions
  and presence; `view.rs` renders the shell.
- `crates/sango/src/session/launch.rs` constructs a `Launch` from library inputs.
  `State::install` is the only installation path. `runtime.rs` owns audio,
  save persistence, and worker teardown, including abandoned launches.
  `update/` holds each session kind's controls and the presentation state
  they act on; `view/` renders, with frame presentation (`frame.rs`), the
  shared HUD (`hud.rs`), and the priming notice (`priming.rs`) split from
  the per-kind screens.
- `crates/sango-session/src/pvp/` separates the public session controls from
  setup, frame driving, network supervision, and recording.
  `replay/` holds the playback session (`session.rs`, `controls.rs`,
  `scrub.rs`, `perspective.rs`); `replay/workers.rs` its three
  loops and `replay/speed.rs` its speed dial.
- `sango-library::loadout` holds the `Selection` policy; its `Resolver`
  (`loadout/resolve.rs`) prepares and validates exact launch inputs. `sango-common-data::model` owns
  save edits and snapshots; UI code formats its validation findings.
- `crates/sango-lobby/src/state.rs` is the lobby state machine; the ready
  handshake (`handshake.rs`), the handoff into a match
  (`state/handoff.rs`), and the reconcile policy (`reconcile.rs`) extend
  it.
- `crates/sango/src/app/downloads.rs` owns download attempts and cancellation;
  `replay_controller.rs` owns deferred playback and analysis jobs.
- `sango-library::rom::load` takes the clean scanned ROM and applies the
  chosen Mod and Patches to it (`mods::apply`);
  `sango-library::replays::open` decodes a recording and resolves both
  seats' games and ROMs (`resolve_roms`): it checks simulation versions,
  applies the recorded Mod and Patches, and refuses a recording made with
  a Tango patch. Playback, analysis and video export all open recordings
  this way.
- `crates/sango-match/src/screens.rs` is the multi-screen geometry the hosts
  and the video exporter present frames through; `seek.rs` holds the
  seek controller and the chase that serves it.
- `crates/sango-library/src/mods.rs` is the library side of Mods and Patches
  (over the `sango-mods` crate): package sources, `scan`, and applying a
  chosen stack to a clean ROM. `catalog.rs` bundles the scanners with the
  rescan pipeline; `download.rs` fetches one package from a mod list and
  checks it against the list's hash and its manifest; `mod_maker.rs`
  builds a package from edited ROMs. The package format itself lives in
  `crates/sango-mods/src/`.
- `crates/sango-common-editor/src/editor/view/screen.rs` composes the editor
  shell. `state.rs` owns preferences and edit transitions, `actions.rs`
  defines inputs and host effects, and `components.rs` contains reusable
  controls. The game's own `-editor` crate renders its sections (for SF3,
  `crates/sango-sf3-editor/src/`: `overview.rs`, `folders.rs`,
  `brothers/` and the rest).

## Dependencies and game features

Declare external dependencies used by multiple crates in the root
`[workspace.dependencies]` table, in alphabetical order. Members inherit
with `dependency.workspace = true`, adding their own features and
`optional = true` where needed. Preserve `default-features` settings:
Cargo adds workspace features to member features, and changing defaults
can pull heavy code into the headless test builds.

When adding a game, register its families in
`crates/sango-library/src/game.rs` and add the corresponding `gamesupport-*`
feature to the library and to the desktop app (`crates/sango/Cargo.toml`).
Include it in each
`gamesupport-all` list and add `sango-<game>?/ui` to the library's
`ui` feature. Frontend game features forward only to the library; the
desktop enables `sango-library/ui`. `tools/check_workspace.py` checks
registration, feature forwarding, shared dependencies, workspace lints,
and architectural dependency boundaries.

Run `cargo fmt --all` after Rust edits. Keep comments about current
behavior and constraints beside the code; keep setup and architecture
explanations in the READMEs. ROM files are local inputs and are ignored
by Git.

## Probe programs

Each crate's `examples/` folder holds probes and one-off tools. Run one with
`cargo run --release -p <crate> --example <name> -- <arguments>`; most need
your own ROM and a recording or two saves. Each file's header says more.

### sango

| Example | Arguments | What it does |
| --- | --- | --- |
| `banner_blink_probe` | `<replay.sangoreplay>:<rom>` | Prints both consoles' MORE n TURN banner blinks per tick of a recorded match. Needs replay and ROM. |
| `display_cost_probe` | `<replay.sangoreplay>:<rom> [--from N] [--ticks N] [--muted]` | Times each display renderer and scale per tick over a recorded match. Needs replay and ROM. |
| `display_share_check` | `<replay.sangoreplay>:<rom> [--from N] [--ticks N] [--scale N] [--compute]` | Compares OpenGL frames shared through Vulkan images with read-back frames. Needs replay, ROM, GL and Vulkan GPU. |
| `late_join_check` | `<replay.sangoreplay>:<rom> --out DIR [--into N] [--frames N] [--max N] [--ticks N] [--watch]` | Checks a late-joining hiding viewer never shows the CUSTOMIZING plate; saves pictures. Needs replay, ROM, output folder. |
| `live_follow_probe` | `<replay.sangoreplay>:<rom> [--seconds N] [--no-hold] [--batch-ms N]` | Measures how far a paced live viewer lags behind relay-style move batches. Needs replay and its ROM. |
| `live_replay_probe` | `<replay.sangoreplay>:<rom> [--info]` | Checks live spectating playback ends on the same state as the normal replay player. Needs replay, unmodded ROM. |
| `render_cost_probe` | `<replay.sangoreplay>:<rom> [--from N] [--ticks N]` | Times a hiding viewer's steps drawing both seats versus neither seat. Needs replay and ROM. |
| `replay_session_probe` | `<replay.sangoreplay>:<rom> ... \| --churn <a>:<rom> <b>:<rom> \| --after <a>:<rom> <b>:<rom>` | Opens real ReplaySessions back to back; `--churn` races the first one's teardown with the second's boot, `--after` plays the first to its end before booting the second. Needs replays and ROMs. |
| `rollback_cost_gl` | `<rom.nds> <save0> <save1> [ticks 3000] [lag 0 3 5]` | Rollback cost with the OpenGL display, set by RC_GL/RC_SHARE env vars. Needs ROM, two saves, GPU. |
| `snapshot_delta_probe` | `<replay.sangoreplay>:<rom> [--every N]` | Reports spectating snapshot sizes, standalone and as zstd deltas, with timings. Needs replay and ROM. |
| `snapshot_probe` | `<replay.sangoreplay>:<rom>` | Checks turn-start snapshots restore to the exact from-start state; reports sizes. Needs replay, unmodded ROM. |
| `spectate_snapshot_check` | `<relay ws url> <replay.sangoreplay>:<rom> [--speed N] [--join-at F] [--go-live-every S]` | End-to-end snapshot spectating through a relay; viewer must match the replay. Needs running relay, replay, ROM. |
| `spectator_hiding_check` | `<replay.sangoreplay>:<rom> --out DIR [--every N] [--hide BITS] [--ticks N] [--lock-on] [--noise-ranges]` | Checks spectator hiding changes no battle state; saves side-by-side pictures. Needs replay and ROM, plus the recording's Mods and Patches in %APPDATA%/Sango/mods when it was made with them. |

### sango-sf3

| Example | Arguments | What it does |
| --- | --- | --- |
| `custom_cursor_lag` | `<rom.nds \| rom0.nds+rom1.nds> <save0> <save1> [taps 12]` | Measures Custom Screen cursor input delay per seat, direct feed off and on. Needs ROM(s), two saves. |
| `flicker_repro` | `<rom> <save0> <save1> <delay0to1> <delay1to0> [ticks]` | Reproduces 3D flicker after rollbacks with uneven per-direction input delays. Needs ROM, two saves. |
| `headless_match` | `<rom.nds[+rom1.nds]> <save0> <save1> [mode subtype] [max_ticks] [--passive1] [--shots DIR] [--peer1-roms A+B] [--lag N]` | Two bot peers play a full rollback match in one process; checks records agree. Needs ROM(s), two saves. |
| `input_feed` | `<rom.nds \| rom0.nds+rom1.nds> <save0> <save1> [seconds 30]` | Compares DataSharing and direct input feeds over scripted presses in a Wave Battle. Needs ROM(s), two saves. |
| `latency_oracle` | `<rom.nds \| rom0.nds+rom1.nds> <save0> <save1> <out prefix> [label]` | Checks in which battle step each press moves the player versus solo timing. Needs ROM(s), two saves. |
| `link_guard_check` | `<rom.nds> <save0> <save1> [trip aid 0\|1]` | Forces a DataSharing link trip and prints battle and link state, guard off and on. Needs ROM, saves. |
| `music_start` | `<rom.nds \| rom0.nds+rom1.nds> <save0> <save1> [sims 10,9] [ticks 900]` | Traps when each console starts battle music and checks both stay in step. Needs ROM(s), two saves. |
| `pacing_probe` | `<rom> <save0> <save1> [ticks 600]` | Counts per tick which outer-loop and scene-runner branches ran in battle pacing. Needs ROM, two saves. |
| `replay_check` | `<replay.sangoreplay> <rom.nds> <out.csv>` | Re-simulates a recording, logs lanes, HP and pads per tick to CSV, summarizes disagreements. Needs replay, ROM. |
| `replay_hashes` | `play <replay.sangoreplay> <rom dir> <out.txt> [--mods DIR] [...] \| diff <a.txt> <b.txt> \| info <replay>...` | Per-tick state hashes of a recording to prove emulator changes alter nothing; diff and info modes. Needs replay, ROM folder. |
| `rollback_cost` | `<rom.nds> <save0> <save1> [ticks 3000] [lag 0 3 5]` | Times rollbacks at given input lags with a bot opponent; SF3_SIM14, RC_HOLD env vars. Needs ROM, saves. |
| `rollback_snapshot_check` | `<rom.nds> <save0> <save1> [--lag N] [--ticks N] [--viewer-hiding] [--replay-engine N]` | Checks spectator snapshots taken from rollback settled state replay identically; times export. Needs ROM, two saves. |
| `sf3_bot_replay` | `<rom0.nds> <rom1.nds> <save0> <save1> <out.sangoreplay> [--ticks N] [--seed S] [--match T,S] [--stats]` | Two seeded random bots play a match, written out as a .sangoreplay. Needs two clean ROMs, two saves. |
| `spectate_card_art` | `<out dir> <rom.nds>...` | Writes live-hud.json, the Spectate card HUD pieces for the relay. Needs an SF3 ROM; used by portraits.sh. |
| `state_hash_check` | `<rom.nds> <replay.sangoreplay> [--rom2 R] [--lag N] [--every N] [--pd N] [--ticks N] [--compare-off] \| <rom.nds> --bot <save0> <save1>` | Checks the in-match desync hash never false-alarms between two honest rollback peers. Needs ROM plus replay or saves. |
| `tick_cost` | `<rom.nds> <save0> <save1> [ticks 600]` | Times one tick for single player, an unprimed pair and a primed match. Needs ROM, two saves. |
| `wifi_timer_check` | `<rom> <save0> <save1> [sim 7] [seconds 130]` | Prints the Wi-Fi Custom Screen timer on both consoles and whether turns auto-start. Needs US Red Joker ROM, saves. |

### sango-sf3-data

| Example | Arguments | What it does |
| --- | --- | --- |
| `max_key_items` | `<in.sav> <out.sav>` | One-off: sets Mr. Hertz and Noise Frags to the cap in DATA01. Needs a save. |
| `max_save` | `<in.sav> <out.sav> <card_order.tsv> <version.nds>` | One-off: maxes Noise win counters, Card Box and Abilities in DATA01. Needs save, card_order.tsv, ROM. |
| `noise_portraits` | `<out dir> <rom.nds>...` | Writes Noise form portrait PNGs and banner-parts.json for the relay's link pages. Needs an SF3 ROM. |

### sango-match

| Example | Arguments | What it does |
| --- | --- | --- |
| `predictor-eval` | `[replay file/dir]...` | Compares remote-input predictors' rollback rates over a replay corpus without an emulator. Needs replay files. From Tango: it reads GBA-style key masks and also takes `.tangoreplay` files. |
| `sf3_input_dump` | `<out.bin> <replay>...` | Dumps both players' per-tick SF3 inputs from recordings into one binary file. Needs replay files. |

### sango-mods

| Example | Arguments | What it does |
| --- | --- | --- |
| `sango_mod` | `pack\|index\|files\|extract\|apply\|diff\|strip ...` | Author tool for Mods and Patches: pack a folder, write the mod list index, list ROM regions, extract a region, apply a package, make a package from clean and edited ROMs (`diff`), take the game's bytes out of a package (`strip`). Needs a folder or ROM. |

### sango-session

| Example | Arguments | What it does |
| --- | --- | --- |
| `gap_modes` | `<recording.wav> <out dir> [seconds 14]` | Writes one WAV per sound gap-filler mode from a Debug sound recording. Needs recording .wav plus its .csv. |

### sango-spectate

| Example | Arguments | What it does |
| --- | --- | --- |
| `stream_check` | `<relay ws url> <replay>... [--speed N] [--drop-at F]` | Streams a recording through a relay to two viewers; checks byte-exact rebuild, times push. Needs running relay, replays. |

`crates/sango-sf3/examples/common/addrs.rs` is not a program: it holds the per-build addresses several of the checks above share.
