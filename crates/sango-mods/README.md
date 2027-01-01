# Sango Mods and Patches

A **Mod** is a big change to many parts of the game. A **Patch** is a small fix or rule tweak. A player loads at most one Mod plus Patches on top of it (the Play tab picks one Patch for now).

Every package is one version of one Mod or Patch, packed as a `.sangomod` file: a zip of a `sango.toml` manifest, an optional `README.md`, and any files its changes name. A package says *what* it changes by name (a file, an overlay, the ARM9 binary), never by position in the ROM. Sango rebuilds the cart around those changes, so two packages work together as long as they keep out of each other's way.

## Making a Patch from your ROM edits

If you've already edited a ROM (with any tool), Sango can write the package for you. Keep a clean copy of the ROM, then:

```bash
cargo run -q --release -p sango-mods --example sango_mod -- diff my_patch "$APPDATA/Sango/roms/ba_us.nds" my_edited_ba_us.nds
```

For a package covering several versions, give one clean/edited pair per version:

```bash
cargo run -q --release -p sango-mods --example sango_mod -- diff my_patch clean_rj.nds edited_rj.nds clean_ba.nds edited_ba.nds
```

It compares each clean ROM with your edited copy file by file and writes `my_patch/sango.toml` plus the files it needs:

- a few changed bytes in a file become `edit`s, each checked against the clean bytes;
- a file whose size changed, or with many bytes changed, becomes a `replace_file` with your copy;
- a new file or overlay becomes `add_file` / `add_overlay`;
- a file that comes out the same in every version is stored once.

Then it checks the package rebuilds every file of your edited ROMs, and says what it couldn't carry over (a changed header title or banner). Open `sango.toml`, fill in the title, description, authors and netplay (and `kind = "mod"` for a big change), and pack it as in step 6 below. After more edits, run `diff` again: your settings are kept and only the changes are written again.

## Making a Patch from scratch

All commands run from the repository root (the `sango` folder that holds `crates/`), with the build environment from the Sango repo's `docs/sango_sf3.md` set up (Git Bash, `source ../tools/env.sh` and its `CARGO_HOME`).

### 1. Find what to change

List everything a change can name, with sizes:

```bash
cargo run -q -p sango-mods --example sango_mod -- files "$APPDATA/Sango/roms/ba_us.nds"
```

You'll see `arm9`, `arm7`, `overlay/0` … `overlay/157`, and file paths such as `datbin/com/sound_data.sdat`. Copy one out to look at or edit:

```bash
cargo run -q -p sango-mods --example sango_mod -- extract "$APPDATA/Sango/roms/ba_us.nds" datbin/com/btl_custom.bin btl_custom.bin
```

### 2. Make a folder with a `sango.toml`

```text
my_patch/
  sango.toml
  README.md            optional; shown on the Patches tab
  files/btl_custom.bin a file your changes ship, if any
```

```toml
format = 1
kind = "patch"                      # or "mod"
name = "my_patch"                   # letters, digits, _ and -; unique
version = "1.0.0"                   # bump it for every release
title = "My patch"                  # what the pickers show
description = "One or two sentences on what it does."
authors = ["Your Name"]
source = "https://…"                # optional
netplay = "isolated"                # see Netplay below
games = ["CRRE_00", "CRBE_00"]      # the ROMs it supports

[[changes]]
# …one block per change, see Changes below
```

The versions are `CRRE_00` (Red Joker US), `CRBE_00` (Black Ace US), `CRRJ_01` (Red Joker JP) and `CRBJ_01` (Black Ace JP).

### 3. Changes

Every change can take `games = ["…"]` to apply to only some of the package's versions.

**Replace a whole file** (any size; the files after it move, and the game follows the file table):

```toml
[[changes]]
type = "replace_file"
file = "datbin/com/btl_custom.bin"
from_package = "files/btl_custom.bin"     # a file in your folder
```

or take it from another ROM the player imported, so the package ships no game data:

```toml
[[changes]]
type = "replace_file"
file = "datbin/com/sound_data.sdat"
from_rom = { games = ["CRRJ_01", "CRBJ_01"], file = "datbin/com/sound_data.sdat" }
```

**Edit bytes** inside a file or code region, without changing its size. `original` is optional but recommended: the patch then refuses to load on a ROM where those bytes differ, instead of corrupting it.

```toml
[[changes]]
type = "edit"
file = "overlay/12"                 # or "arm9", "arm7", a file path
offset = 0x1a4                      # from the start of that region
original = "00 20 70 47"
bytes = "01 20 70 47"
```

Offsets are into the region as stored on the cart. Some overlays (and possibly the ARM9 binary) are stored compressed; edit those through `replace_file` with a rebuilt copy instead.

**Add a file** to a directory the cart already has. The cart is repacked around it: the new file takes the number its name sorts into, every file after it moves up by one, and the file tables say so (the game finds files through them).

```toml
[[changes]]
type = "add_file"
file = "datbin/jpn/font12_12.bin"
from_package = "files/font12_12.bin"
```

When the new file copies something from the game (a font built from the game's own letters, say), ship a patch instead, so the package carries only what's new. `patch_of` names the part of the game it starts from:

```toml
[[changes]]
type = "add_file"
file = "datbin/jpn/font12_12.bin"
patch = "files/font12_12.bin.bps"
patch_of = "arm9"
```

**Package a Mod or Patch** and `sango_mod diff` look for such copies and write it this way by themselves; `sango_mod strip <folder> <clean.nds> …` does it for a package you already have. Only exact copies are found.

**Add an ARM9 overlay** (new code). It has to take the next free overlay id; the fields are its overlay table entry, which the game loads it by. Its file goes after the last overlay's.

```toml
[[changes]]
type = "add_overlay"
overlay = 158
from_package = "files/overlay_158.bin"
ram_address = 0x0219c5c0
bss_size = 0x15c
static_init_start = 0x0219c5c0
static_init_end = 0x0219c5c4
```

Two packages that both add files clash; adding a file or an overlay clashes with nothing else.

**Whole-ROM BPS**, for an existing ROM hack. A Patch may carry one too, but it only fits the exact cart it was made from, so it has to be the lowest Patch, with no Mod. Sango works out what it touched by comparing the cart before and after:

```toml
[[changes]]
type = "bps"
patch = "roms/CRBE_00.bps"
games = ["CRBE_00"]
```

### Save editor display

A `[display]` table changes how Sango's save viewer/editor shows a ROM running the package (the game itself is untouched):

```toml
[display]
standard_letters = true   # show full-width letters and symbols (Ａ, ｂ, １, ＋) as standard ones, so names search as plain text
reload_editor = true      # picking or dropping it reloads the editor's data (default: yes for a Mod, no for a Patch)
hidden_label = "standard" # how live spectating writes "Hidden" over a hidden card's name: "japanese" (かくれた),
                          # "full_width" (Ｈｉｄｄｅｎ) or "standard" (Hidden); left out, the version's own
                          # (US "Hidden", JP かくれた). The top Patch that sets it wins, then the Mod.
```

### Save editor rules

An `[editor]` table loosens what the save editor allows for a ROM running the package, for a package that changes what the game itself allows. It never changes the game:

```toml
[editor]
version_exclusive_cards = false  # either version's Giga cards can go in any folder (default true: each version's own)
unobtainable_cards = true        # offer the cards the game has but never gives out (PegasusMagic GX,
                                 # LeoKingdom GX, DragonSky GX); default false
```

When several packages set them, any one loosening a rule is enough. A package can be nothing but these rules (no `[[changes]]`): it then leaves the ROM alone and isn't part of netplay, so your opponent doesn't need it. Picking or dropping a package with `[editor]` rules reloads the editor.

### Startup

A package that shows a screen of its own before the game (a credits picture, say) and waits for a button there has to name that button:

```toml
[startup]
press = "a"   # a, b, x, y, l, r, start, select, up, down, left or right
```

Matches, replays and live spectating go from power-on to the battle by themselves, and tap this button until the game starts. Without it, the match never starts. In single player the player presses it. Needs Sango 1.0.1: older versions refuse a package with a `[startup]` table.

It is pressed again and again, so several screens in a row that take the same button are fine. To check it, pick the package and start Training: it starts the same way a match does, without an opponent. In the **Package a Mod or Patch** form this is **Button for a screen before the game**, under Advanced.

### 4. Netplay

The same values as a Tango patch:

| `netplay` | plays against |
|---|---|
| `"isolated"` (default) | only players with the same package at the same version |
| `"vanilla"` | anyone, with or without it. For changes that can't affect the match, like sound |
| `"group:NAME"` | anyone whose packages declare the same group, e.g. so 1.0.1 plays 1.0.0 |

One difference from Tango: whatever the value, **your opponent must have your package installed**. Each PC runs both players' consoles, so theirs runs yours with your packages. A Mod can't be `vanilla`.

If you're not sure a change is safe as `vanilla`, test it: `headless_match` with `--peer1-roms` runs a match where one PC sees your console patched and the other doesn't; if the peers' records disagree, it isn't vanilla.

### 5. When packages clash

Patches are applied in the order set on the Play tab's **Patches Selection** screen, the top one winning: where two Patches (or a Patch and the Mod) change the same file or the same bytes, the higher one's change is what stays. An edit's `original` bytes are checked against the cart as the Mod left it, before any Patch, so a Patch still loads when another one below it changed those bytes.

Two clashes can't be settled by order, and Sango refuses the combination (saying why on that screen):

- one package resizes `arm9` or `arm7` and another changes any code, since a resize moves the binary's later parts in memory (a resized overlay is fine: overlays load at fixed addresses);
- two packages both add or remove files.

A package can also refuse others by name (any version), whatever the order:

```toml
incompatible_with = ["rnr3_english"]   # never with these
only_with = ["sf3_custom_no_touch"]    # or: only with these, nothing else alongside
```

These go with the other top-level keys, above the first `[[changes]]`. Left out, packages go together as above, the top Patch winning.

The order is part of what both players need to match in netplay.

### 6. Pack it and add it to your mod list

```bash
cargo run -q -p sango-mods --example sango_mod -- pack my_patch "$APPDATA/Sango/mods/my_patch-1.0.0.sangomod"
cargo run -q -p sango-mods --example sango_mod -- index "$APPDATA/Sango/mods"
```

To try a package outside the app first, build a ROM with it:

```bash
cargo run -q -p sango-mods --example sango_mod -- apply my_patch-1.0.0.sangomod "$APPDATA/Sango/roms/ba_us.nds" test.nds
```

`index` writes `index.json`, the mod list, describing every package under that folder with its size and hash. Then press **Reload** on the Patches tab (or Settings → Mods and Patches). Your patch shows on the Patches tab and in the Play tab's Patch dropdown for the versions it supports.

A `.sangomod` dropped into `%APPDATA%\Sango\mods` loads even without an index entry. To share a list, put the folder anywhere (or on a web server) and set **Mod list** in Settings to its path or URL.

### 7. Publish it on Sango's mod list

Every copy of Sango reads Sango's main mod list, so a package listed there is available to every player. You host the package and your own list. The main list only points at your list, so you can publish new versions without asking us.

1. Make a folder on any website you control, for example `https://example.com/sango/`. Put your `.sangomod` files in it, and run `sango_mod index` on that folder to write its `index.json`. That `index.json` lists every version, with each file's size and hash. Upload it with the packages.
2. Ask us to add your package. We add one line to the main list that hands your package name to your list's address:

   ```json
   "sources": { "my_patch": "https://example.com/sango/index.json" }
   ```

3. From then on you publish by uploading files: a new version is a new `.sangomod` plus a fresh `index.json`. Players see it within 15 minutes. Nothing downloads by itself: a player downloads it with a button in Sango, and opponents, replays and spectators get it when they need it.

The rules:

- You're responsible for what's in your package. Don't put files from the game in it: ship patches, which take the game's part from the player's own ROM. The packing tools do this for exact copies they find, but they can't find everything, so check your files yourself. We may withdraw a package from the main list if it breaks this rule.
- Your list can only publish the package name we gave you. Any other name on it is ignored, so a new package needs a new entry from us.
- A published version never changes. Sango remembers each version's hash the first time it sees it, and refuses a different file under the same version. Fixing something always means a new version number.
- To withdraw a version, a broken one say, keep its file and its entry, and name it in your list's `redacted`:

  ```json
  "redacted": { "my_patch": ["1.0.0"] }
  ```

  Nobody can pick it any more, but matches with players who still use it, and replays made with it, keep working. `sango_mod index` keeps this part when it writes the list again.
- Don't remove a version from your list: opponents and replays that need it couldn't download it any more.
