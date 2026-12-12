"""Write the open source licenses page for the Sango website.

Usage: python tools/licenses.py METADATA.json OUT.html

METADATA.json is `cargo metadata --format-version 1` for the Sango build
(same patches, features and target as the release build): from this
folder, with the release build's environment and `--config` patches,

    cargo metadata --offline --format-version 1 <patches> --no-default-features \
        --features tango/gamesupport-sf3 --filter-platform x86_64-pc-windows-gnullvm

OUT.html is sango-spectate-server/licenses.html, served at /licenses. The
page lists
every third-party crate the `sango` binary is built from (normal and build
dependencies, not dev ones), grouped by license text like Tango's licenses
page, plus the native libraries and assets Sango ships that Cargo doesn't
know about. Sango's own workspace crates are left out: they are Sango.
"""

import html
import json
import os
import re
import sys
from collections import defaultdict

# Which license to show when a crate offers a choice ("MIT OR Apache-2.0"):
# the first of these that the crate offers.
PREFERENCE = [
    "MIT", "Apache-2.0", "Zlib", "BSD-3-Clause", "BSD-2-Clause", "ISC",
    "0BSD", "MIT-0", "Unlicense", "CC0-1.0", "BSL-1.0", "Unicode-3.0",
    "Unicode-DFS-2016", "MPL-2.0", "Apache-2.0 WITH LLVM-exception",
    "LGPL-2.1-or-later", "GPL-3.0-or-later",
]

NAMES = {
    "MIT": "MIT License",
    "Apache-2.0": "Apache License 2.0",
    "Zlib": "zlib License",
    "BSD-3-Clause": "BSD 3-Clause License",
    "BSD-2-Clause": "BSD 2-Clause License",
    "ISC": "ISC License",
    "0BSD": "BSD Zero Clause License",
    "MIT-0": "MIT No Attribution",
    "Unlicense": "The Unlicense",
    "CC0-1.0": "Creative Commons Zero v1.0 Universal",
    "BSL-1.0": "Boost Software License 1.0",
    "Unicode-3.0": "Unicode License v3",
    "MPL-2.0": "Mozilla Public License 2.0",
    "GPL-3.0-or-later": "GNU General Public License v3.0 or later",
    "OpenSSL": "OpenSSL License",
    "LicenseRef-ring": "ring's license (ISC, OpenSSL and MIT parts)",
    "LicenseRef-webpki": "webpki's license (ISC style)",
    "OFL-1.1": "SIL Open Font License 1.1",
    "Apache-2.0 WITH LLVM-exception": "Apache License 2.0 with LLVM Exception",
    "LGPL-2.1-or-later": "GNU Lesser General Public License v2.1 or later",
    "GPL-2.0-or-later": "GNU General Public License v2.0 or later",
}

# Hints in a license file's name, checked in order.
FILE_HINTS = [
    ("APACHE", "Apache-2.0"), ("MIT", "MIT"), ("ZLIB", "Zlib"),
    ("BSD", None), ("ISC", "ISC"), ("UNLICENSE", "Unlicense"),
    ("BOOST", "BSL-1.0"), ("BSL", "BSL-1.0"), ("MPL", "MPL-2.0"),
    ("CC0", "CC0-1.0"), ("UNICODE", "Unicode-3.0"), ("GPL", "GPL-3.0-or-later"),
]

# What a license file says, for files whose name says nothing.
CONTENT_HINTS = [
    ("Apache License", "Apache-2.0"),
    ("Permission is hereby granted, free of charge", "MIT"),
    ("This software is provided 'as-is'", "Zlib"),
    ("This software is provided ‘as-is’", "Zlib"),
    ("Permission to use, copy, modify, and/or distribute", None),
    ("This is free and unencumbered software", "Unlicense"),
    ("Boost Software License", "BSL-1.0"),
    ("Mozilla Public License", "MPL-2.0"),
    ("CC0", "CC0-1.0"),
    ("UNICODE LICENSE", "Unicode-3.0"),
    ("GNU GENERAL PUBLIC LICENSE", "GPL-3.0-or-later"),
    ("Redistribution and use in source and binary forms", None),
]

# Shipped with Sango but not a crate: (name, url, license, license url, what).
NATIVE = [
    ("melonDS", "https://melonds.kuribo64.net/", "GPL-3.0-or-later",
     "https://github.com/melonDS-emu/melonDS/blob/master/LICENSE",
     "the Nintendo DS emulator core"),
    ("mGBA", "https://mgba.io/", "MPL-2.0",
     "https://github.com/mgba-emu/mgba/blob/master/LICENSE",
     "the Game Boy Advance emulator core"),
    ("libdatachannel", "https://github.com/paullouisageneau/libdatachannel", "MPL-2.0",
     "https://github.com/paullouisageneau/libdatachannel/blob/master/LICENSE",
     "WebRTC connections for netplay"),
    ("libjuice", "https://github.com/paullouisageneau/libjuice", "MPL-2.0",
     "https://github.com/paullouisageneau/libjuice/blob/master/LICENSE",
     "ICE, part of libdatachannel"),
    ("usrsctp", "https://github.com/sctplab/usrsctp", "BSD-3-Clause",
     "https://github.com/sctplab/usrsctp/blob/master/LICENSE.md",
     "SCTP, part of libdatachannel"),
    ("libSRTP", "https://github.com/cisco/libsrtp", "BSD-3-Clause",
     "https://github.com/cisco/libsrtp/blob/main/LICENSE",
     "SRTP, part of libdatachannel"),
    ("ANGLE", "https://chromium.googlesource.com/angle/angle", "BSD-3-Clause",
     "https://chromium.googlesource.com/angle/angle/+/refs/heads/main/LICENSE",
     "OpenGL ES on Direct3D (libEGL.dll, libGLESv2.dll)"),
    ("FFmpeg", "https://ffmpeg.org/", "GPL-2.0-or-later",
     "https://ffmpeg.org/legal.html",
     "replay video export (ffmpeg.exe, built with --enable-gpl)"),
    ("x264", "https://www.videolan.org/developers/x264.html", "GPL-2.0-or-later",
     "https://code.videolan.org/videolan/x264/-/blob/master/COPYING",
     "H.264 encoding inside ffmpeg.exe"),
    ("LLVM libc++ and libunwind", "https://llvm.org/", "Apache-2.0 WITH LLVM-exception",
     "https://github.com/llvm/llvm-project/blob/main/libcxx/LICENSE.TXT",
     "the C++ runtime (libc++.dll, libunwind.dll)"),
    ("Noto fonts", "https://fonts.google.com/noto", "OFL-1.1",
     "https://openfontlicense.org/open-font-license-official-text/",
     "Noto Sans, Noto Sans JP/SC/TC, Noto Sans Mono and Noto Emoji"),
]


def split_top(expr, word):
    """Split `expr` on ` word ` outside parentheses."""
    parts, depth, start, i = [], 0, 0, 0
    token = f" {word} "
    while i < len(expr):
        c = expr[i]
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
        elif depth == 0 and expr.startswith(token, i):
            parts.append(expr[start:i])
            i += len(token)
            start = i
            continue
        i += 1
    parts.append(expr[start:])
    return [p.strip() for p in parts]


def strip_parens(expr):
    expr = expr.strip()
    while expr.startswith("(") and expr.endswith(")") and split_top(expr[1:-1], "OR") and _balanced(expr[1:-1]):
        expr = expr[1:-1].strip()
    return expr


def _balanced(s):
    depth = 0
    for c in s:
        depth += c == "("
        depth -= c == ")"
        if depth < 0:
            return False
    return depth == 0


def rank(ids):
    return max((PREFERENCE.index(i) if i in PREFERENCE else len(PREFERENCE)) for i in ids)


def choose(expr, have=()):
    """The license ids a crate is used under: the best choice of each OR,
    preferring a choice the crate ships the text of (`have`)."""
    expr = strip_parens(expr.replace("/", " OR "))
    alternatives = split_top(expr, "OR")
    if len(alternatives) > 1:
        picks = [choose(a, have) for a in alternatives]
        return min(picks, key=lambda ids: (not all(i in have for i in ids), rank(ids)))
    ands = split_top(expr, "AND")
    if len(ands) > 1:
        out = []
        for a in ands:
            out += choose(a, have)
        return out
    return [expr]


def license_files(root):
    out = []
    try:
        names = os.listdir(root)
    except OSError:
        return out
    for name in sorted(names):
        upper = name.upper()
        if upper.startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "COPYRIGHT")):
            path = os.path.join(root, name)
            if os.path.isfile(path):
                out.append(path)
    return out


def classify(path, text):
    upper = os.path.basename(path).upper()
    if upper.startswith("UNLICENSE"):
        return "Unlicense"
    for hint, lic in FILE_HINTS:
        if hint in upper.replace("LICENSE", "").replace("LICENCE", ""):
            if lic:
                return lic
            break
    head = text[:3000]
    if "UNICODE LICENSE" in head.upper() or "Unicode, Inc." in head:
        return "Unicode-3.0"
    if "Boost Software License" in head or "to any person or organization obtaining" in head:
        return "BSL-1.0"
    if "Redistribution and use in source and binary forms" in head:
        return "BSD-3-Clause" if "Neither the name" in head or "names of its contributors" in head else "BSD-2-Clause"
    if "Permission to use, copy, modify, and/or distribute" in head or "Permission to use, copy, modify, and distribute" in head:
        return "ISC" if "provided that the above" in head else "0BSD"
    for hint, lic in CONTENT_HINTS:
        if hint in head and lic:
            return lic
    return None


def normalize(text):
    return re.sub(r"\s+", " ", text).strip()


def main(meta_path, out_path):
    meta = json.load(open(meta_path, encoding="utf-8"))
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = next(p["id"] for p in meta["packages"] if p["name"] == "tango" and p["source"] is None)
    workspace = set(meta["workspace_members"])

    used, stack = set(), [root]
    while stack:
        pid = stack.pop()
        if pid in used:
            continue
        used.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] in (None, "build") for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])

    # (license id, normalized text) -> {"text", "crates"}
    groups = {}
    missing = defaultdict(list)  # license id -> crates without a file for it
    for pid in sorted(used, key=lambda i: (packages[i]["name"], packages[i]["version"])):
        pkg = packages[pid]
        # Sango's own crates (Tango's, carried on) are Sango itself.
        if pid in workspace and pkg["name"].startswith("tango"):
            continue
        crate = {"name": pkg["name"], "version": pkg["version"],
                 "url": pkg.get("repository") or pkg.get("homepage")
                 or (f"https://crates.io/crates/{pkg['name']}" if (pkg["source"] or "").startswith("registry") else None)}
        root_dir = os.path.dirname(pkg["manifest_path"])
        files = []
        for path in license_files(root_dir):
            text = open(path, encoding="utf-8", errors="replace").read()
            files.append((path, text, classify(path, text)))
        if pkg["license"]:
            wanted = choose(pkg["license"], {f[2] for f in files})
        elif pkg["license_file"]:
            wanted = [f"LicenseRef-{pkg['name']}"]
            path = os.path.join(root_dir, pkg["license_file"])
            files = [(path, open(path, encoding="utf-8", errors="replace").read(), wanted[0])]
        else:
            wanted = ["NOASSERTION"]
        for lic in wanted:
            found = [f for f in files if f[2] == lic]
            if not found and len(files) == 1 and len(wanted) == 1 and files[0][2] is None:
                found = files
            if not found:
                missing[lic].append(crate)
                continue
            for _, text, _ in found:
                key = (lic, normalize(text))
                group = groups.setdefault(key, {"lic": lic, "text": text.strip(), "crates": []})
                if crate not in group["crates"]:
                    group["crates"].append(crate)

    by_license = defaultdict(list)
    for group in groups.values():
        by_license[group["lic"]].append(group)
    counts = defaultdict(set)
    for group in groups.values():
        for c in group["crates"]:
            counts[group["lic"]].add((c["name"], c["version"]))
    for lic, crates in missing.items():
        for c in crates:
            counts[lic].add((c["name"], c["version"]))
    for name, _, lic, _, _ in NATIVE:
        counts[lic].add((name, ""))

    order = sorted(counts, key=lambda l: (-len(counts[l]), l))
    e = html.escape

    def crate_link(c):
        label = e(f"{c['name']} {c['version']}".strip())
        return f'<a href="{e(c["url"])}">{label}</a>' if c.get("url") else label

    out = []
    out.append("""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Open source licenses · Sango</title>
<meta name="description" content="The open source projects Sango is built from, and their licenses.">
<style>
@font-face{font-family:"Noto Sans";src:url("/fonts/NotoSans-Regular.ttf") format("truetype");font-display:swap}
:root{color-scheme:dark;--surface:#0e1011;--pane:#1b1d1c;--text:#eceeed;--accent:#e6b422;
--muted:color-mix(in srgb,var(--text) 75%,var(--surface))}
body{margin:0;background:var(--surface);color:var(--text);font:16px/1.6 "Noto Sans",system-ui,sans-serif}
main{max-width:960px;margin:0 auto;padding:32px 16px 64px}
a{color:var(--accent)}
h1{font-size:28px;margin:0 0 8px}
h2{font-size:20px;margin:40px 0 12px}
h3{font-size:16px;margin:0 0 8px}
p,li{color:var(--muted)}
.pane{background:var(--pane);border:1px solid color-mix(in srgb,var(--accent) 20%,transparent);border-radius:8px;padding:16px;margin:12px 0}
.used{margin:0 0 12px;padding:0;list-style:none;display:flex;flex-wrap:wrap;gap:4px 14px;font-size:14px}
pre{white-space:pre-wrap;font:12px/1.5 ui-monospace,Consolas,monospace;color:var(--muted);max-height:320px;overflow:auto;margin:0;
background:var(--surface);border-radius:6px;padding:12px}
.overview{columns:2 280px;padding-left:20px}
.count{color:var(--muted);font-size:14px}
</style>
</head>
<body>
<main>
<h1>Open source licenses</h1>
<p><a href="/">Sango</a> would not exist without these open source projects. This page lists every one Sango is built from or ships with, and the license each is used under. It is generated from Sango's build.</p>
""")
    out.append('<h2>Based on Tango</h2>\n<div class="pane"><p>Sango is a fork of <a href="https://github.com/tangobattle/tango">Tango</a> by the Tango developers, '
               'licensed under the <a href="https://www.gnu.org/licenses/gpl-3.0.html">GNU General Public License v3.0 or later</a>. '
               'Sango itself is released under the same license; its source is on <a href="https://github.com/sangosf/sango">GitHub</a>.</p></div>\n')
    out.append("<h2>Overview</h2>\n<ul class=\"overview\">\n")
    for lic in order:
        out.append(f'<li><a href="#{e(slug(lic))}">{e(NAMES.get(lic, lic))}</a> <span class="count">({len(counts[lic])})</span></li>\n')
    out.append("</ul>\n")

    out.append("<h2>Libraries and assets</h2>\n<p>Shipped with Sango, outside Rust's package manager.</p>\n")
    for name, url, lic, lic_url, what in NATIVE:
        out.append(f'<div class="pane"><h3><a href="{e(url)}">{e(name)}</a></h3><p>{e(what)}. '
                   f'License: <a href="{e(lic_url)}">{e(NAMES.get(lic, lic))}</a>.</p></div>\n')

    out.append("<h2>Rust crates</h2>\n")
    for lic in order:
        if lic not in by_license and lic not in missing:
            continue
        out.append(f'<h2 id="{e(slug(lic))}" style="font-size:18px">{e(NAMES.get(lic, lic))}</h2>\n')
        for group in sorted(by_license.get(lic, []), key=lambda g: -len(g["crates"])):
            out.append('<div class="pane"><ul class="used">')
            out.extend(f"<li>{crate_link(c)}</li>" for c in group["crates"])
            out.append(f'</ul><pre>{e(group["text"])}</pre></div>\n')
        if lic in missing:
            out.append('<div class="pane"><ul class="used">')
            out.extend(f"<li>{crate_link(c)}</li>" for c in missing[lic])
            spdx = f"https://spdx.org/licenses/{lic.split(' ')[0]}.html"
            out.append(f'</ul><p>These crates ship no license file; they use the standard text of the '
                       f'<a href="{e(spdx)}">{e(NAMES.get(lic, lic))}</a>.</p></div>\n')
    out.append("</main>\n</body>\n</html>\n")
    open(out_path, "w", encoding="utf-8", newline="\n").write("".join(out))
    total = sum(len(v) for v in counts.values())
    print(f"{len(used)} packages in the tree, {total} license uses, {len(groups)} texts, "
          f"{sum(len(v) for v in missing.values())} without a file; wrote {out_path}")


def slug(lic):
    return re.sub(r"[^a-z0-9]+", "-", lic.lower()).strip("-")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
