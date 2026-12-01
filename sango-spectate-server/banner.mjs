// The link embed's banner (pages.mjs): both players' Noise portraits, each
// one's HP box, and "VS" between them, as the Spectate tab's match boxes
// draw them, at 2x (400x108). The pieces are the game's art, made from the
// user's own ROM by tools/portraits.sh into `banner-parts.json` (never in
// the repo); this only puts them together, with Node's own zlib for the
// PNG. Nothing a player typed is ever drawn: only a Noise form (0-11) and
// an HP number per side.
//
// Layout at 1x (200x54, transparent; the project owner's sketch, measured
// pixel by pixel):
//
//   P1 portrait (40x48) at (0, 3)        P2 portrait at (160, 3)
//   P1 HP box (48x18) at (45, 3)         P2 HP box at (107, 3)
//   "VS" banner (48x16) at (76, 26)

import { readFileSync, statSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";

export const BANNER_W = 200;
export const BANNER_H = 54;
export const SCALE = 2;
const LAYOUT = {
  portraits: [
    [0, 3],
    [160, 3],
  ],
  hp: [
    [45, 3],
    [107, 3],
  ],
  vs: [76, 26],
};
const FORMS = 12;
/// The HP box shows up to 4 digits (`HudArt::hp_box`).
const MAX_HP = 9999;

export const picture = (o) => {
  if (o == null || !Number.isInteger(o.w) || !Number.isInteger(o.h) || typeof o.rgba !== "string") throw new Error("bad picture");
  const rgba = Buffer.from(o.rgba, "hex");
  if (rgba.length !== o.w * o.h * 4) throw new Error("bad picture size");
  return { w: o.w, h: o.h, rgba };
};

/// An RGBA canvas; `put` draws a picture over it (source over).
export function canvas(w, h) {
  const px = Buffer.alloc(w * h * 4);
  const put = (p, x0, y0) => {
    for (let y = 0; y < p.h; y++) {
      const ty = y0 + y;
      if (ty < 0 || ty >= h) continue;
      for (let x = 0; x < p.w; x++) {
        const tx = x0 + x;
        if (tx < 0 || tx >= w) continue;
        const s = (y * p.w + x) * 4;
        const a = p.rgba[s + 3];
        if (a === 0) continue;
        const d = (ty * w + tx) * 4;
        if (a === 255 || px[d + 3] === 0) {
          p.rgba.copy(px, d, s, s + 4);
          continue;
        }
        // Partly see-through over something: blend (the game's art is
        // all opaque or clear, so this is only a fallback).
        const da = px[d + 3] / 255;
        const sa = a / 255;
        const oa = sa + da * (1 - sa);
        for (let c = 0; c < 3; c++) px[d + c] = Math.round((p.rgba[s + c] * sa + px[d + c] * da * (1 - sa)) / oa);
        px[d + 3] = Math.round(oa * 255);
      }
    }
  };
  return { w, h, px, put };
}

/// The HP box with `hp` right-aligned (none: an empty box), 48x18: left
/// cap, blank cells, the digits, right cap, and the shadow under it, as
/// `HudArt::hp_box` builds it.
export function hpBox(parts, hp) {
  const box = canvas(48, 18);
  const digits = hp == null ? "" : String(Math.min(hp, MAX_HP));
  const cells = [parts.hp.left, ...Array(4 - digits.length).fill(parts.hp.blank), ...[...digits].map((d) => parts.hp.digits[d]), parts.hp.right];
  cells.forEach((c, i) => box.put(c, 8 * i, 0));
  const shadow = [parts.hp.shadow[0], ...Array(4).fill(parts.hp.shadow[1]), parts.hp.shadow[2]];
  shadow.forEach((c, i) => box.put(c, 8 * i, 16));
  return { w: 48, h: 18, rgba: box.px };
}

/// RGBA pixels as a PNG (8-bit RGBA, no filtering).
export function encodePng(w, h, px) {
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(td) >>> 0);
    return Buffer.concat([len, td, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) px.copy(raw, y * (w * 4 + 1) + 1, y * w * 4, (y + 1) * w * 4);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/// Banners from the parts in `partsPath`, made on request and kept (the
/// inputs are few: 12 x 12 forms and the HP numbers).
export function makeBanners(partsPath) {
  let parts = null;
  let partsMtime = null;
  const cache = new Map();
  const CACHE_MAX = 512;

  /// The parts, read again when the file changes (a new deploy of the
  /// art); null when there are none.
  function load() {
    let mtime;
    try {
      mtime = statSync(partsPath).mtimeMs;
    } catch {
      parts = null;
      partsMtime = null;
      return null;
    }
    if (mtime === partsMtime) return parts;
    try {
      const j = JSON.parse(readFileSync(partsPath, "utf8"));
      const portraits = j.portraits.map((p) => (p == null ? null : picture(p)));
      if (portraits.length !== FORMS || portraits[0] == null) throw new Error("bad portraits");
      parts = {
        portraits,
        hp: {
          left: picture(j.hp.left),
          right: picture(j.hp.right),
          blank: picture(j.hp.blank),
          digits: j.hp.digits.map(picture),
          shadow: j.hp.shadow.map(picture),
        },
        vs: picture(j.vs),
      };
      if (parts.hp.digits.length !== 10 || parts.hp.shadow.length !== 3) throw new Error("bad HP cells");
    } catch (e) {
      console.error(`banner parts ${partsPath}: ${e.message}`);
      parts = null;
    }
    partsMtime = mtime;
    cache.clear();
    return parts;
  }

  return {
    /// Whether banners can be made.
    available: () => load() != null,
    /// The banner PNG for Noise forms `forms` (0-11; P1, P2) and HP
    /// numbers `hps` (0-9999, or null for an empty box); null when there
    /// are no parts or an input is out of range.
    png(forms, hps) {
      const p = load();
      if (p == null) return null;
      if (!forms.every((f) => Number.isInteger(f) && f >= 0 && f < FORMS)) return null;
      if (!hps.every((h) => h == null || (Number.isInteger(h) && h >= 0 && h <= MAX_HP))) return null;
      const key = `${forms.join("-")}-${hps.map((h) => h ?? "x").join("-")}`;
      const hit = cache.get(key);
      if (hit) {
        cache.delete(key);
        cache.set(key, hit);
        return hit;
      }
      const c = canvas(BANNER_W, BANNER_H);
      for (let i = 0; i < 2; i++) {
        // A form whose portrait the cart lacks: No Noise's, as the list.
        c.put(p.portraits[forms[i]] ?? p.portraits[0], ...LAYOUT.portraits[i]);
        c.put(hpBox(p, hps[i]), ...LAYOUT.hp[i]);
      }
      c.put(p.vs, ...LAYOUT.vs);
      // Whole pixels, twice the size.
      const W = BANNER_W * SCALE;
      const H = BANNER_H * SCALE;
      const big = Buffer.alloc(W * H * 4);
      for (let y = 0; y < H; y++) {
        for (let x = 0; x < W; x++) {
          const s = ((y >> 1) * BANNER_W + (x >> 1)) * 4;
          c.px.copy(big, (y * W + x) * 4, s, s + 4);
        }
      }
      const png = encodePng(W, H, big);
      cache.set(key, png);
      if (cache.size > CACHE_MAX) cache.delete(cache.keys().next().value);
      return png;
    },
  };
}
