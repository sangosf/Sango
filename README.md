# Sango

Sango provides rollback netplay for Mega Man Star Force 3 (Ryuusei no
Rockman 3), with a desktop frontend, a save editor, live spectating, and
replay playback and video export. Bring your own legally dumped ROMs:
Sango ships none of the game's data and reads what it needs (sounds,
pictures, text) from the ROMs you import.

Sango is a fork of [Tango](https://github.com/tangobattle/tango), the
rollback netplay frontend for the Mega Man Battle Network games, and
builds on its emulation and netplay work. Its DS netplay core comes from
Sango's forks of Tango's [melonds-rs](https://github.com/sangosf/melonds-rs),
[melonDS](https://github.com/sangosf/melonDS),
[melonds-rollback](https://github.com/sangosf/melonds-rollback) and
[getgud](https://github.com/sangosf/getgud). Everyone who made this
possible is listed in [SANGO_CREDITS.md](SANGO_CREDITS.md) and
[TANGO_CREDITS.md](TANGO_CREDITS.md).

## Build and run

Install Rust stable, a C/C++ compiler, CMake, Ninja, and Protocol Buffers
(`protoc`). Native dependencies include emulator and networking libraries
built from source. Platform package lists are in
[the CI workflow](.github/workflows/ci.yaml), and the release setup is in
[the release workflow](.github/workflows/release.yaml).

```sh
cargo run --release --bin sango
```

Use `cargo build --release --bin sango` to build without launching.
Platform packaging scripts in `linux/`, `macos/`, and `win/` use the
optimized `release-dist` profile.

## Find your way around

| Area | Location | Responsibility |
| --- | --- | --- |
| Desktop app | `sango` | Application state, tabs, input/audio/video, spectate links, Discord presence |
| Library | `sango-library` | Game registry, catalogs, shared loadout preparation and stats persistence |
| Mods and Patches | `sango-mods` | The package format, stacking rules, building the ROM a loadout plays |
| Sessions | `sango-session` | Single-player, optional netplay, training, replay drivers |
| Match engine | `sango-match` | Backend interfaces, rollback coordination, audio, telemetry |
| Emulator | `sango-backend-melonds` | The DS implementation (melonDS) |
| Lobby and wire protocol | `sango-lobby`, `sango-net-protocol` | Lobby state and wire messages |
| Transport / platform | `sango-net`, `sango-platform` | Connections, reconnect, shared tasks and timers |
| Replays | `sango-replay`, `sango-replay-renderer` | Recording format and video export |
| Spectating | `sango-spectate` | Streaming a live match to the relay and watching one |
| Game interface | `sango-gamesupport` | ROM identity, save/editor contracts, engine hooks |
| Per-game support | `sango-<game>` | Registration and game-specific engine integration |
| Save and ROM data | `sango-<game>-data` | Binary layouts, parsing, assets |
| Save editors | `sango-<game>-editor` | Per-game editor presentation |
| Shared game support | `sango-common-data`, `sango-common-editor` | Parsing, editor state and controls |
| Shared UI | `sango-ui` | Styles, widgets, animation, copy feedback |
| Matchmaking server | `servers/sango-matchmaking-server/` | Pairs players by link code (Cloudflare Worker, TypeScript, not a Cargo crate) |
| Spectating relay | `servers/sango-spectate-server/` | Relays live matches to viewers, serves the spectate pages (Node.js, not a Cargo crate) |

Every Rust crate lives in `crates/<crate>/` and is listed in the root
`Cargo.toml`'s `members`; the two servers live in `servers/`. The game
crates and `sango-backend-melonds` are in `members` but not in
`default-members`. A plain root build uses `default-members`.

[ARCHITECTURE.md](ARCHITECTURE.md) lists every crate, says where each
feature lives, and traces session startup, netplay, and replay processing. [CONTRIBUTING.md](CONTRIBUTING.md) documents checks and
how to add a game or dependency.

## License

GPL-3.0-or-later, like Tango; see [LICENSE](LICENSE). Sango links
GPL-licensed [melonDS](https://melonds.kuribo64.net/), and the game-support
crates in this repository use the same license. The vendored crates in
`vendor/` keep their own licenses.

Mega Man Star Force and Ryuusei no Rockman are trademarks of Capcom. Sango
is a fan project, not affiliated with or endorsed by Capcom.
