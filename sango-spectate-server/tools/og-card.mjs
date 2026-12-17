// The main page's link preview picture (Open Graph, 1200x630): Sango's
// logo, name and tagline on the match cards' pane colour, with the site's
// constellation backdrop for decoration.
//   node tools/og-card.mjs [out.png] [width] [round]
// (default: og-card.png next to server.mjs, 1200 wide). The match cards'
// edge (banner.mjs): 8 px corners and a 1.25 px accent line at 20%, in the
// picture's own pixels. `round`: the corners outside it see-through, as
// Discord's copy of a match card; otherwise filled with the card colour,
// as other apps' copy (c=1).
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const here = (p) => fileURLToPath(new URL(`../${p}`, import.meta.url));
const { Resvg } = createRequire(import.meta.url)("@resvg/resvg-js");

const W = 1200;
// How far inside the edge the decoration stays.
const INSET = 40;
const H = 630;
const ACCENT = [230, 180, 34];
const PANE = [0x1b, 0x1d, 0x1c];
const TEXT = "#eceeed";
const MUTED = "#b5b6b6";
const glow = (a) => `rgb(${ACCENT.join(",")})" fill-opacity="${a.toFixed(3)}`;
const mix = (a, b, t) => a.map((c, i) => Math.round(c * (1 - t) + b[i] * t));
const hex = (c) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

const constellations = JSON.parse(readFileSync(here("constellations.json"), "utf8"));
const iconPath = [here("icon.png"), here("../sango/src/icon.png")].find(existsSync);
const icon = readFileSync(iconPath).toString("base64");
const fontsDir = [here("fonts/"), here("../sango/fonts/")].find((d) => existsSync(`${d}NotoSans-Regular.ttf`));

let svg = "";
const circle = (x, y, r, a, stroke = false) => {
  svg += stroke
    ? `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r.toFixed(2)}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${a.toFixed(3)}" stroke-width="1.5"/>`
    : `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r.toFixed(2)}" fill="rgb(${ACCENT})" fill-opacity="${a.toFixed(3)}"/>`;
};

// As spectate.js draws them, scaled up for the bigger picture.
function constellation(c, x, y, size, boost) {
  const pts = c.stars.map(([px, py, mag]) => [x + px * size, y + py * size, mag]);
  const d = c.lines.map(([a, b]) => `M${pts[a][0].toFixed(1)} ${pts[a][1].toFixed(1)}L${pts[b][0].toFixed(1)} ${pts[b][1].toFixed(1)}`).join("");
  svg += `<path d="${d}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${(0.16 * boost).toFixed(3)}" stroke-width="1.6"/>`;
  for (const [px, py, mag] of pts) {
    const r = 1.3 * Math.max(1.2, Math.min(3.4, 3.4 - 0.5 * mag));
    if (mag < 2.2) {
      circle(px, py, r * 4, 0.04 * boost);
      circle(px, py, r * 2.4, 0.12 * boost, true);
    }
    circle(px, py, r, 0.45 * boost);
  }
}

function sparkle(x, y, r, a) {
  circle(x, y, r * 0.9, a * 0.18);
  const w = r * 0.22;
  const pts = [[0, -r], [w, -w], [r, 0], [w, w], [0, r], [-w, w], [-r, 0], [-w, -w]].map(([dx, dy]) => `${(x + dx).toFixed(1)},${(y + dy).toFixed(1)}`);
  svg += `<polygon points="${pts.join(" ")}" fill="rgb(${ACCENT})" fill-opacity="${a.toFixed(3)}"/>`;
}

function heartbeat(fraction, fromLeft, alpha) {
  const y = H * fraction;
  const amp = H * 0.05;
  const x = (d) => (fromLeft ? INSET + d : W - INSET - d);
  let d = W * 0.04;
  let lift = 0;
  const p = [[x(0), y], [x(d), y]];
  for (const rise of [-1, 2.4, -1.9, 0.5]) {
    d += (Math.abs(rise) * amp) / 2.4;
    lift += rise;
    p.push([x(d), y - lift * amp]);
  }
  const end = x(d + W * 0.05);
  p.push([end, y]);
  const path = p.map(([px, py], i) => `${i ? "L" : "M"}${px.toFixed(1)} ${py.toFixed(1)}`).join("");
  for (const [width, op] of [[8, alpha * 0.25], [2, alpha]]) {
    svg += `<path d="${path}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${op.toFixed(3)}" stroke-width="${width}" stroke-linejoin="round"/>`;
  }
  circle(end, y, amp * 0.22, alpha * 0.25);
  circle(end, y, 4.5, alpha * 2.2);
}

// Background: the pane colour with the backdrop's soft accent wash at the top.
const top = mix(PANE, ACCENT, 0.06);
const bottom = mix(PANE, [0, 0, 0], 0.2);
svg += `<defs><linearGradient id="wash" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${hex(top)}"/><stop offset="0.55" stop-color="${hex(PANE)}"/><stop offset="1" stop-color="${hex(bottom)}"/></linearGradient></defs>`;
svg += `<rect width="${W}" height="${H}" fill="url(#wash)"/>`;

// Decoration on both sides of the centred words, all of it kept a margin
// inside the card's edge (nothing touches the line). Fixed picks, so the
// picture is the same every time it's made.
const slots = [[0.15, 0.30, 0.26, 1, 0], [0.86, 0.28, 0.24, 0.9, 3], [0.12, 0.74, 0.18, 0.75, 6],
  [0.88, 0.74, 0.20, 0.8, 9]];
for (const [x, y, size, boost, i] of slots) constellation(constellations[i % constellations.length], W * x, H * y, H * size, boost);
heartbeat(0.9, true, 0.15);
heartbeat(0.12, false, 0.11);
for (const [x, y, r, a] of [[0.27, 0.14, 12, 0.28], [0.31, 0.22, 7, 0.2], [0.74, 0.86, 11, 0.26], [0.69, 0.79, 6, 0.18], [0.07, 0.50, 7, 0.2], [0.94, 0.52, 7, 0.2]]) {
  sparkle(W * x, H * y, r, a);
}

// The site's own hero: the logo above the name and the tagline, centred.
const LOGO = 190;
svg += `<image href="data:image/png;base64,${icon}" x="${(W - LOGO) / 2}" y="70" width="${LOGO}" height="${LOGO}"/>`;
const mid = W / 2;
svg += `<text x="${mid}" y="368" text-anchor="middle" font-family="Noto Sans" font-size="104" fill="rgb(${ACCENT})">Sango</text>`;
svg += `<text x="${mid}" y="450" text-anchor="middle" font-family="Noto Sans" font-size="40" fill="${TEXT}">A rollback netcode solution for the</text>`;
svg += `<text x="${mid}" y="502" text-anchor="middle" font-family="Noto Sans" font-size="40" fill="${TEXT}">Mega Man Star Force series of games.</text>`;

const outW = Number(process.argv[3] ?? W);
const outH = Math.round((outW * H) / W);
const round = process.argv[4] === "round";
const k = W / outW;
const corner = 8 * k;
const line = 1.25 * k;
// Everything inside the card's rounded shape, then its edge line.
const doc = `<svg xmlns="http://www.w3.org/2000/svg" width="${outW}" height="${outH}" viewBox="0 0 ${W} ${H}">` +
  (round ? "" : `<rect width="${W}" height="${H}" fill="${hex(PANE)}"/>`) +
  `<defs><clipPath id="card"><rect width="${W}" height="${H}" rx="${corner}"/></clipPath></defs>` +
  `<g clip-path="url(#card)">${svg}</g>` +
  `<rect x="${line / 2}" y="${line / 2}" width="${W - line}" height="${H - line}" rx="${corner - line / 2}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="0.2" stroke-width="${line}"/></svg>`;
const png = new Resvg(doc, { font: { fontFiles: [`${fontsDir}NotoSans-Regular.ttf`], loadSystemFonts: false, defaultFontFamily: "Noto Sans" } }).render().asPng();
const out = process.argv[2] ?? here("og-card.png");
writeFileSync(out, png);
console.log(out, png.length);
