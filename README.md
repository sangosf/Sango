# Tango

Sango provides rollback netplay for Mega Man Star Force 3, with desktop
frontend, save editors, and replay playback and video export.

## Build and run

Install Rust stable, a C/C++ compiler, CMake, Ninja, and Protocol Buffers
(`protoc`). Native dependencies include emulator and networking libraries
built from source. Platform package lists and release setup are in
[the native CI workflow](.github/workflows/ci.yaml).

```sh
cargo run --release --bin sango
```

The desktop app enables all supported games by default. For a build with
only one game, disable the defaults explicitly:

```sh
cargo run --release --bin sango --no-default-features --features gamesupport-sf3
```

Use `cargo build --release --bin sango` to build without launching.
Platform packaging scripts in `linux/`, `macos/`, and `win/` use the
optimized `release-dist` profile.

## Find your way around

| Area | Location | Responsibility |
| --- | --- | --- |
| Desktop app | `tango` | Application state, tabs, native input/audio/video, updates |
| Library | `tango-library` | Game registry, catalogs, shared loadout preparation and stats persistence |
| Sessions | `tango-session` | Single-player, optional netplay, training, replay drivers |
| Match engine | `tango-match` | Backend interfaces, rollback coordination, audio, telemetry |
| Emulators | `tango-backend-mgba`, `tango-backend-melonds` | GBA and DS implementations |
| Matchmaking | `tango-lobby`, `tango-net-protocol` | Lobby state and wire messages |
| Transport / platform | `tango-net`, `tango-platform` | Connections, reconnect, portable tasks and timers |
| Replays | `tango-replay`, `tango-replay-renderer` | Recording format and video export |
| Game interface | `tango-gamesupport` | ROM identity, save/editor contracts, engine hooks |
| Per-game support | `tango-gamesupport-<game>` | Registration and game-specific engine integration |
| Save and ROM data | `tango-gamesupport-<game>-dataview` | Binary layouts, parsing, assets |
| Save editors | `tango-gamesupport-<game>-ui` | Per-game editor presentation |
| Shared game support | `tango-gamesupport-common-*` | Parsing, editor state and controls |
| Shared UI | `tango-ui` | Styles, widgets, animation, copy feedback |

Per-game crates join the workspace through path dependencies. A plain
root build uses `default-members`.

[ARCHITECTURE.md](ARCHITECTURE.md) traces session startup, netplay, and
replay processing. [CONTRIBUTING.md](CONTRIBUTING.md) documents checks and
how to add a game or dependency.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE) and [TANGO_CREDITS.md](TANGO_CREDITS.md).
Tango links GPL-licensed [melonDS](https://melonds.kuribo64.net/).
The game-support crates in this repository use the same license.
