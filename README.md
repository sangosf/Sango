<div align="center">

<img src="crates/sango/src/icon.png" width="128" alt="Sango logo">

<h1>Sango<sup><sup><h6><sub>Sango's name: a pun on the Japanese words for 3 (San) and 号 (Gō), its logo is a fusion of the two characters.</sub></h6></sup></sup></h1>

**Rollback netplay for the Mega Man Star Force / Ryuusei no Rockman series**

[Website](https://sango.f-00.xyz) - [Download](https://github.com/sangosf/sango/releases/latest/download/sango-x86_64-windows.exe) - [Community Discord server](https://discord.gg/tW7dxYbgEP)

</div>

Sango is a free and open source rollback netcode solution for the Mega Man Star Force series of games, featuring a save editor, live spectating, replays, and support for Mods and Patches.

No ROMs are included. They have to be dumped from the original cartridges.

## Supported games

| Game | Status |
| --- | --- |
| Mega Man Star Force 3 / Ryuusei no Rockman 3 | ✅ Supported (US and Japan) |
| Mega Man Star Force 2 / Ryuusei no Rockman 2 | ❌ (Work in progress) |
| Mega Man Star Force / Ryuusei no Rockman | ❌ (Work in progress) |

## Supported platforms

| Platform | Status |
| --- | --- |
| Windows (64-bit) | Supported |
| Linux | Supported through [Wine](https://www.winehq.org/), using the Windows version |
| macOS | Currently unavailable, but planned |

## Getting started

1. Download and run [the installer](https://github.com/sangosf/sango/releases/latest/download/sango-x86_64-windows.exe).
2. Once the program has opened, follow the setup screen. Clean ROMs of both Black Ace and Red Joker from the same region are required to go past the setup screen.
3. On the Play tab, pick a game and a save, then press **Search**. Players who enter the same link code are matched together. Not entering a code starts searching for an opponent on the default code. To look for people to play against, joining the [Mega Man Star Force PvP Community](https://discord.gg/tW7dxYbgEP) Discord server is highly recommended.

On Windows, everything is in `%APPDATA%\Sango` unless the data folder is changed in the Settings.

## Building from source

Requires Rust (stable), a C/C++ compiler, CMake, Ninja and Protocol Buffers (`protoc`). On Windows, the MSVC toolchain and [LLVM](https://llvm.org/) are needed. The full setup is in the [release workflow](.github/workflows/release.yaml).

```sh
cargo run --release --bin sango
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for how the code is organized and [CONTRIBUTING.md](CONTRIBUTING.md) for the checks to run before a change.

## Credits

Sango is based on [Tango](https://github.com/tangobattle/tango) and runs the games using [melonDS](https://melonds.kuribo64.net/). It is built upon the work of many people listed in [SANGO_CREDITS.md](SANGO_CREDITS.md) and [TANGO_CREDITS.md](TANGO_CREDITS.md).

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The crates in `vendor/` keep their own licenses.

Mega Man Star Force and Ryuusei no Rockman are trademarks of Capcom. Sango is a fan project, not affiliated with or endorsed by Capcom.
