// The link embed's banner (pages.mjs): both players' Noise portraits, each
// one's HP box, and "VS" between them, as the Spectate tab's match boxes
// draw them, at 1x on a Spectate-tab card (#1b1d1c, a faint accent edge,
// rounded corners) with a 12 px margin, and each player's name under
// their portrait in Noto Sans (224x97). The pieces are the game's art,
// made from the user's own ROM by tools/portraits.sh into
// `banner-parts.json` (never in the repo); this only puts them together,
// with Node's own zlib for the PNG and resvg for the card and the names.
// Everything drawn comes from the picture's address: a Noise form (0-11),
// an HP number and a name per side.
//
// Layout of the art at 1x (200x54; the project owner's sketch, measured
// pixel by pixel):
//
//   P1 portrait (40x48) at (0, 3)        P2 portrait at (160, 3)
//   P1 HP box (48x18) at (45, 3)         P2 HP box at (107, 3)
//   "VS" banner (48x16) at (76, 26)

import { existsSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { crc32, deflateSync } from "node:zlib";

export const BANNER_W = 200;
export const BANNER_H = 54;

// The picture as served (1x, the owner's pick of 2026-12-10): the art on
// a Spectate-tab card (the pane colour, a 1 px accent hairline at 20%,
// rounded corners) with a margin around it, and each player's name
// centered under their portrait in Sango's font at its 125% size.
/// The art's pixel size in the picture.
const ART_SCALE = 1;
const MARGIN = 12;
/// Where the art goes: its portraits' tops (y = 3) on the margin.
const ART_X = MARGIN;
const ART_Y = MARGIN - 3 * ART_SCALE;
const NAME_SIZE = 16.25;
/// The names' row: its top under the portraits (which end at y = 51),
/// its height, and the baseline inside it.
const NAME_TOP = ART_Y + 51 * ART_SCALE + 3;
const NAME_ROW = 22;
const NAME_BASELINE = 17;
/// Two names keep this much space between them at the middle.
const NAME_GAP = 4;
/// Goes up with each change to how the picture looks: it is in the
/// picture's address, which Cloudflare and Discord keep for a day.
export const PICTURE_STYLE = 3;
export const PICTURE_W = BANNER_W * ART_SCALE + 2 * MARGIN;
export const PICTURE_H = NAME_TOP + NAME_ROW + MARGIN;
const BACKGROUND = [0x1b, 0x1d, 0x1c, 255];
/// The card: Iced's pane at 125% (tango-ui widgets::pane).
const CARD_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="${PICTURE_W}" height="${PICTURE_H}">` +
  `<rect width="${PICTURE_W}" height="${PICTURE_H}" rx="5" fill="#1b1d1c"/>` +
  `<rect x="0.5" y="0.5" width="${PICTURE_W - 1}" height="${PICTURE_H - 1}" rx="4.5" fill="none" stroke="#e6b422" stroke-opacity="0.2"/></svg>`;
const TEXT = "#eceeed";
const TEXT_RGB = [0xec, 0xee, 0xed];

/// The fonts (as the web pages serve them): deployed next to this file, or
/// the app's own in the repo. Noto Sans, and the CJK ones for names that
/// need them.
const fontsDir = [new URL("./fonts/", import.meta.url), new URL("../tango/fonts/", import.meta.url)].find((u) =>
  existsSync(new URL("NotoSans-Regular.ttf", u)));
const fontPath = (f) => fileURLToPath(new URL(f, fontsDir));
const LATIN_FONTS = ["NotoSans-Regular.ttf"];
const CJK_FONTS = ["NotoSansJP-Regular.otf", "NotoSansSC-Regular.otf", "NotoSansTC-Regular.otf"];
/// resvg draws the names; without it (or the fonts) a banner has none.
let Resvg = null;
try {
  Resvg = createRequire(import.meta.url)("@resvg/resvg-js").Resvg;
} catch (e) {
  console.error(`banner names off: ${e.message}`);
}

const xmlEsc = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/// One name drawn on a transparent strip: its pixels and the columns its
/// ink covers (null: nothing drawn).
function drawName(name) {
  if (Resvg == null || fontsDir == null) return null;
  const files = [...LATIN_FONTS, ...(/[^\u0000-ɏ]/.test(name) ? CJK_FONTS : [])].map(fontPath).filter((f) => existsSync(f));
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${PICTURE_W * 3}" height="${NAME_ROW}">` +
    `<text x="${NAME_SIZE}" y="${NAME_BASELINE}" font-family="Noto Sans, Noto Sans JP, Noto Sans SC, Noto Sans TC" font-size="${NAME_SIZE}" fill="${TEXT}">${xmlEsc(name)}</text></svg>`;
  const img = new Resvg(svg, { font: { fontFiles: files, loadSystemFonts: false, defaultFontFamily: "Noto Sans" } }).render();
  const px = img.pixels;
  let minX = Infinity;
  let maxX = -1;
  for (let y = 0; y < img.height; y++) {
    for (let x = 0; x < img.width; x++) {
      if (px[(y * img.width + x) * 4 + 3]) {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
      }
    }
  }
  return maxX < 0 ? null : { px, w: img.width, h: img.height, minX, width: maxX - minX + 1 };
}

/// The card's pixels (drawn once): resvg's, or a plain plate without it.
let cardPx = null;
function card() {
  if (cardPx) return cardPx;
  if (Resvg) {
    // resvg's pixels are premultiplied; a PNG's are not.
    cardPx = Buffer.from(new Resvg(CARD_SVG).render().pixels);
    for (let i = 0; i < cardPx.length; i += 4) {
      const a = cardPx[i + 3];
      if (a && a < 255) for (let k = 0; k < 3; k++) cardPx[i + k] = Math.min(255, Math.round((cardPx[i + k] * 255) / a));
    }
  } else {
    cardPx = Buffer.alloc(PICTURE_W * PICTURE_H * 4);
    for (let i = 0; i < PICTURE_W * PICTURE_H; i++) cardPx.set(BACKGROUND, i * 4);
  }
  return cardPx;
}

/// A name that fits `max` pixels: shortened with "…" when it is wider.
function fitName(name, max) {
  let chars = [...name];
  let drawn = drawName(name);
  while (drawn && drawn.width > max && chars.length > 1) {
    chars = chars.slice(0, -1);
    drawn = drawName(`${chars.join("").trimEnd()}…`);
  }
  return drawn;
}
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
    png(forms, hps, names = ["", ""]) {
      const p = load();
      if (p == null) return null;
      if (!forms.every((f) => Number.isInteger(f) && f >= 0 && f < FORMS)) return null;
      if (!hps.every((h) => h == null || (Number.isInteger(h) && h >= 0 && h <= MAX_HP))) return null;
      const key = JSON.stringify([forms, hps, names]);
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
      // The card, then the art in whole pixels (it is all opaque or clear).
      const W = PICTURE_W;
      const H = PICTURE_H;
      const big = Buffer.from(card());
      for (let y = 0; y < BANNER_H * ART_SCALE; y++) {
        for (let x = 0; x < BANNER_W * ART_SCALE; x++) {
          const s = (Math.floor(y / ART_SCALE) * BANNER_W + Math.floor(x / ART_SCALE)) * 4;
          if (c.px[s + 3]) c.px.copy(big, ((ART_Y + y) * W + ART_X + x) * 4, s, s + 4);
        }
      }
      // Each name centered under its portrait; a wide one stays inside
      // the margin and grows toward the middle, then gets "…".
      const half = W / 2;
      for (let i = 0; i < 2; i++) {
        const t = names[i] ? fitName(names[i], half - MARGIN - NAME_GAP / 2) : null;
        if (t == null) continue;
        const center = ART_X + (LAYOUT.portraits[i][0] + 20) * ART_SCALE;
        let x0 = Math.round(center - t.width / 2);
        x0 = i === 0 ? Math.max(MARGIN, Math.min(x0, half - NAME_GAP / 2 - t.width))
          : Math.min(W - MARGIN - t.width, Math.max(x0, half + NAME_GAP / 2));
        for (let y = 0; y < t.h; y++) {
          for (let x = 0; x < t.width; x++) {
            const s = (y * t.w + t.minX + x) * 4;
            const a = t.px[s + 3] / 255;
            if (a === 0) continue;
            const d = ((NAME_TOP + y) * W + x0 + x) * 4;
            for (let k = 0; k < 3; k++) big[d + k] = Math.round(TEXT_RGB[k] * a + big[d + k] * (1 - a));
          }
        }
      }
      const png = encodePng(W, H, big);
      cache.set(key, png);
      if (cache.size > CACHE_MAX) cache.delete(cache.keys().next().value);
      return png;
    },
  };
}
