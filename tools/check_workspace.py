#!/usr/bin/env python3
"""Check shared dependency and game-feature conventions (Python 3.11+)."""

from collections import defaultdict
from pathlib import Path
import re
import sys
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
DEPENDENCY_TABLES = ("dependencies", "dev-dependencies", "build-dependencies")


def check(root: Path) -> list[str]:
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
    shared = workspace["dependencies"]
    external = defaultdict(set)
    errors = []
    game_sets = {}

    for path in sorted(root.glob("crates/*/Cargo.toml")):
        manifest = tomllib.loads(path.read_text())
        name = manifest["package"]["name"]
        label = str(path.relative_to(root))
        if not manifest.get("lints", {}).get("workspace"):
            errors.append(f"{label}: inherit workspace lints")

        sections = [manifest, *manifest.get("target", {}).values()]
        for section in sections:
            for table in DEPENDENCY_TABLES:
                for dependency, spec in section.get(table, {}).items():
                    if isinstance(spec, str):
                        spec = {"version": spec}
                    if "path" in spec:
                        continue
                    external[dependency].add(label)
                    if dependency in shared and not spec.get("workspace"):
                        errors.append(f"{label}: {dependency} must inherit its workspace dependency")

        features = manifest.get("features", {})
        if "gamesupport-all" in features:
            games = {feature for feature in features if feature.startswith("gamesupport-")} - {"gamesupport-all"}
            enabled = features["gamesupport-all"]
            if len(enabled) != len(set(enabled)) or set(enabled) != games:
                errors.append(f"{label}: gamesupport-all must list every game feature exactly once")
            game_sets[name] = games
            if name == "sango-library":
                expected_ui = {"sango-gamesupport/ui", *(f"sango-{game.removeprefix('gamesupport-')}?/ui" for game in games)}
                if set(features.get("ui", [])) != expected_ui:
                    errors.append(f"{label}: ui must enable editors weakly for every optional game")
                registered = set(re.findall(
                    r'"(gamesupport-[a-z0-9]+)"\s*=>',
                    (root / "crates/sango-library/src/game.rs").read_text(),
                ))
                if registered != games:
                    errors.append(f"{label}: game features must match the registry")
            else:
                for game in games:
                    if features[game] != [f"sango-library/{game}"]:
                        errors.append(f"{label}: {game} must forward only to sango-library")

    for dependency, manifests in sorted(external.items()):
        if len(manifests) > 1 and dependency not in shared:
            errors.append(f"{dependency}: used by multiple crates; declare its version in workspace.dependencies")
    for dependency in sorted(shared.keys() - external.keys()):
        errors.append(f"workspace.dependencies: {dependency} is unused")
    if game_sets and any(games != next(iter(game_sets.values())) for games in game_sets.values()):
        errors.append("desktop and library game features must agree")
    return errors


def game_registrations(root: Path) -> set[str]:
    """Each game's registration crate (`sango-sf3` for the `gamesupport-sf3`
    feature), as opposed to its `-data`/`-editor` halves or the shared
    `sango-common-*` crates."""
    features = tomllib.loads((root / "crates/sango-library/Cargo.toml").read_text()).get("features", {})
    return {f"sango-{feature.removeprefix('gamesupport-')}" for feature in features
            if feature.startswith("gamesupport-") and feature != "gamesupport-all"}


# Session files that may write to disk themselves: each one writes only a
# diagnostics log into the logs folder (`diag::log_dir` or
# `diag::netplay_log_dir`), never a save, replay or stats file, which go
# through the host's adapters.
DIAGNOSTIC_LOGS = {
    "audio/record.rs",  # the Debug tab's sound recording (WAV + CSV)
    "pvp/driver.rs",  # the per-tick netplay timing log
    "pvp/netlog.rs",  # the netplay log and its pruning
    "replay/timing.rs",  # the replay viewer's timing log
    "singleplayer.rs",  # single-player's timing log
}


def check_boundaries(root: Path) -> list[str]:
    errors = []
    allowed = {
        "sango-match": set(),
        "sango-net-protocol": set(),
        "sango-platform": set(),
        "sango-replay": set(),
        "sango-ui": set(),
        "sango-net": {"sango-platform", "sango-net-protocol"},
        "sango-lobby": {"sango-net", "sango-platform", "sango-net-protocol"},
        "sango-backend-melonds": {"sango-match"},
        "sango-replay-renderer": {"sango-match"},
        "sango-mods": set(),
        "sango-spectate": {"sango-replay"},
        "sango-gamesupport": {"sango-match"},
        "sango-common-data": {"sango-gamesupport"},
        "sango-session": {
            "sango-gamesupport", "sango-match", "sango-net", "sango-net-protocol", "sango-platform", "sango-replay",
        },
        "sango-library": {
            "sango-gamesupport", "sango-common-data", "sango-match", "sango-mods",
            "sango-net-protocol", "sango-replay", *game_registrations(root),
        },
    }
    for crate, permitted in allowed.items():
        manifest = tomllib.loads((root / "crates" / crate / "Cargo.toml").read_text())
        for section in [manifest, *manifest.get("target", {}).values()]:
            for dependency, spec in section.get("dependencies", {}).items():
                if not (isinstance(spec, dict) and "path" in spec):
                    continue
                if dependency not in permitted:
                    errors.append(f"{crate}: forbidden layer dependency {dependency}")
    for path in (root / "crates/sango-session/src").rglob("*.rs"):
        label = path.relative_to(root / "crates/sango-session/src").as_posix()
        if "std::fs::" in path.read_text() and label not in DIAGNOSTIC_LOGS:
            errors.append(f"crates/sango-session/src/{label}: session persistence must use a host adapter")
    return errors


def check_resolved_boundaries(root: Path, cargo_args: list[str]) -> list[str]:
    errors = []
    checks = {
        "sango-common-data": {"iced", "sango-ui"},
        "sango-library": {"iced", "sango-ui", "sango-session", "sango-lobby", "sango-net"},
        "sango-session": {"iced", "sango-net", "datachannel-wrapper", "tango-signaling"},
        "sango-lobby": {"iced", "sango-library", "sango-session", "sango-match", "melonds"},
    }
    for crate, forbidden in checks.items():
        result = subprocess.run(["cargo", "tree", "--locked", "--offline", "--no-default-features", "-p", crate,
                                 "--edges", "normal", "--prefix", "none", "--format", "{p}", *cargo_args],
                                cwd=root, text=True, capture_output=True)
        if result.returncode:
            errors.append(f"{crate}: cannot inspect dependency graph: {result.stderr.strip()}")
            continue
        packages = {line.split()[0] for line in result.stdout.splitlines() if line.strip()}
        for dependency in sorted(packages & forbidden):
            errors.append(f"{crate}: headless dependency graph includes {dependency}")
    return errors


def main() -> int:
    errors = check(ROOT) + check_boundaries(ROOT)
    # Anything after `--` goes to `cargo tree`, such as the `--config patch.…`
    # keys a local build uses for the patched libraries.
    args, cargo_args = sys.argv[1:], []
    if "--" in args:
        args, cargo_args = args[:args.index("--")], args[args.index("--") + 1:]
    if "--resolved" in args:
        errors.extend(check_resolved_boundaries(ROOT, cargo_args))
    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        return 1
    print("Workspace dependencies, features, and architecture boundaries are consistent.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
