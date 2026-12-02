import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { canvas, encodePng, hpBox, picture } from "./banner.mjs";

const MAX_HUD_NUMBER = 9999;
const HP_BUG_EVERY = [0, 30, 20, 15, 10];
const clamp = (n, max) => Math.min(Math.max(0, n | 0), max);
const requiredPicture = (source) => {
  const parsed = picture(source);
  if (!parsed || parsed.w < 1 || parsed.h < 1 || parsed.w > 88 || parsed.h > 18) {
    throw new Error("invalid HUD picture");
  }
  return parsed;
};

// Recompose the same Noise Gauge cells as HudArt::noise_gauge.
function noiseGauge(art, band, noise) {
  if (noise == null) return art.hidden[band][0];
  const gauge = canvas(48, 17);
  gauge.put(art.noiseBoxes[band], 0, 1);
  [...String(Math.floor(noise / 10)).padStart(3)].forEach((digit, i) => {
    if (digit !== " ") gauge.put(art.noiseDigits[digit], 8 + i * 8, 0);
  });
  gauge.put(art.noiseDecimals[noise % 10], 32, 0);
  gauge.put(art.noisePercent, 40, 0);
  return { w: 48, h: 17, rgba: gauge.px };
}

// Match list_score_banner and result_kind in the desktop Spectate tab.
function finalScore({ bar, digits, dash }, a, b) {
  const cells = String(a).length + String(b).length + 7;
  const score = canvas(cells * 8, 16);
  const [left, middle, right] = bar;
  const first = [...String(a)];
  const second = [...String(b)];
  const parts = [left, middle, ...first.map(() => middle), middle, dash, middle,
    ...second.map(() => middle), middle, right];
  parts.forEach((part, i) => score.put(part, i * 8, 0));
  first.forEach((digit, i) => score.put(digits[digit], (i + 2) * 8, 0));
  second.forEach((digit, i) => score.put(digits[digit], (i + 5 + first.length) * 8, 0));
  return { w: score.w, h: score.h, rgba: score.px };
}

function resultKind(match, seat) {
  if (match.error) return null;
  if (match.disconnected === 1 || match.disconnected === 2) return match.disconnected === seat + 1 ? 3 : 2;
  const [a, b] = match.roundsWon ?? [];
  return !match.disconnected && b != null && a !== b ? Number((a > b) === (seat === 0)) : null;
}

function disconnectLabel(reason) {
  // DisconnectReason in proto/spectate.proto.
  if (reason === 1) return "Connection timed out";
  if (reason === 2) return "Manual disconnection";
  return "Disconnect reason unavailable";
}

function endedStatus(started, ended) {
  const length = Math.max(0, Math.floor((ended - started) / 1000));
  const two = (n) => String(n).padStart(2, "0");
  const duration = length >= 3600 ? `${Math.floor(length / 3600)}h${two(Math.floor(length / 60) % 60)}m`
    : `${Math.floor(length / 60)}m`;
  const minutes = Math.max(0, Math.floor((Date.now() - ended) / 60_000));
  const [n, unit] = minutes < 60 ? [minutes, "minute"]
    : minutes < 1440 ? [Math.floor(minutes / 60), "hour"] : [Math.floor(minutes / 1440), "day"];
  return `${duration}${two(length % 60)}s · ${n ? `${n} ${unit}${n === 1 ? "" : "s"} ago` : "just now"}`;
}

export function makeLiveCard({ portraitsDir, noiseForms, gameName, esc }) {
  const hudPath = join(portraitsDir, "live-hud.json");
  let art = null;
  let modified = null;
  let atlas = null;
  const images = new Map();
  const tip = (id, label) => label ? ` id="${id}" tabindex="0" data-tip="${esc(label)}"` : "";

  function loadArt() {
    const stamp = statSync(hudPath, { throwIfNoEntry: false })?.mtimeMs ?? null;
    if (modified === stamp) return art;
    modified = stamp;
    images.clear();
    atlas = null;
    art = null;
    if (stamp == null) return art;
    try {
      const source = JSON.parse(readFileSync(hudPath, "utf8"));
      art = {
        hp: source.hp.map((set) => ({
          hp: { left: requiredPicture(set.left), right: requiredPicture(set.right), blank: requiredPicture(set.blank),
            digits: set.digits.map(requiredPicture), shadow: set.shadow.map(requiredPicture) },
        })),
        hidden: source.hidden.map((band) => band.map(requiredPicture)),
        noiseBoxes: source.noiseBoxes.map(requiredPicture),
        noiseDigits: source.noiseDigits.map(requiredPicture),
        noiseDecimals: source.noiseDecimals.map(requiredPicture),
        noisePercent: requiredPicture(source.noisePercent),
        turns: source.turns.map(requiredPicture),
        ended: source.ended && {
          results: source.ended.results.map(requiredPicture), draw: requiredPicture(source.ended.draw),
          error: requiredPicture(source.ended.error), disconnect: requiredPicture(source.ended.disconnect),
          bar: source.ended.bar.map(requiredPicture), digits: source.ended.digits.map(requiredPicture),
          dash: requiredPicture(source.ended.dash), grey: source.ended.grey.map((p) => p && picture(p)),
        },
      };
      if (art.hp.length !== 3 || art.hp.some(({ hp }) => hp.digits.length !== 10 || hp.shadow.length !== 3) ||
          art.hidden.length !== 3 || art.hidden.some((band) => !band[0]) || art.noiseBoxes.length !== 3 ||
          art.noiseDigits.length !== 10 || art.noiseDecimals.length !== 10 || art.turns.length !== 100) {
        throw new Error("wrong number of HUD pieces");
      }
    } catch (error) {
      console.error(`live HUD ${hudPath}: ${error.message}`);
      art = null;
    }
    return art;
  }

  // The browser uses the same cells as the relay's static fallback, at
  // whole pixels, without asking the relay to render each battle step.
  function hudAtlas() {
    if (!loadArt()) return null;
    if (atlas) return atlas;
    const pictures = [];
    const cellWidth = 88;
    function add(p) {
      const x = (pictures.length % 8) * cellWidth;
      const y = Math.floor(pictures.length / 8) * 18;
      pictures.push({ p, x, y });
      return [x, y, p.w, p.h];
    }
    const hp = art.hp.map(({ hp }) => ({
      left: add(hp.left), right: add(hp.right), blank: add(hp.blank),
      digits: hp.digits.map(add), shadow: hp.shadow.map(add),
    }));
    const noise = {
      boxes: art.noiseBoxes.map(add), digits: art.noiseDigits.map(add),
      decimals: art.noiseDecimals.map(add), percent: add(art.noisePercent),
      hidden: art.hidden.map((band) => [0, 1, 2].map((frame) => add(band[frame] ?? band[0]))),
    };
    const sheet = canvas(8 * cellWidth, Math.ceil(pictures.length / 8) * 18);
    for (const { p, x, y } of pictures) sheet.put(p, x, y);
    const png = encodePng(sheet.w, sheet.h, sheet.px);
    atlas = JSON.stringify({ hp, noise, src: `data:image/png;base64,${png.toString("base64")}` });
    return atlas;
  }

  function hudImage(key, make, label, cls, available = Boolean(art)) {
    if (!available) return `<span class="${cls} hud-text">${esc(label)}</span>`;
    let img = images.get(key);
    if (!img) {
      const { w, h, rgba } = make();
      img = { w, h, src: `data:image/png;base64,${encodePng(w, h, rgba).toString("base64")}` };
      images.set(key, img);
      if (images.size > 256) images.delete(images.keys().next().value);
    }
    return `<img class="${cls}" src="${img.src}" width="${img.w}" height="${img.h}" alt="${esc(label)}">`;
  }

  function player(pl, live, seat, animated, outcome, finished, idPrefix, disconnectReason) {
    const form = noiseForms[pl.form ?? 0][1];
    const face = [form, "none"].find((name) => existsSync(join(portraitsDir, `${name}.png`)));
    const lost = outcome === 0 || outcome === 3;
    const grey = lost && (art?.ended?.grey[pl.form ?? 0] ?? art?.ended?.grey[0]);
    const portrait = grey ? hudImage(`grey/${pl.form ?? 0}`, () => grey, pl.noise ?? "", "portrait")
      : face ? `<img${lost ? ' class="portrait-muted"' : ""} src="/portraits/${face}.png" width="40" height="48" alt="${esc(pl.noise ?? "")}" title="${esc(pl.noise ?? "")}">`
      : `<span class="face-space">${esc(pl.noise ?? "")}</span>`;
    let vitals = "";
    if (live) {
      const hp = clamp(finished && live.maxHp ? live.maxHp : live.hp, MAX_HUD_NUMBER);
      const palette = !finished && live.maxHp > 0 && live.hp < Math.floor(live.maxHp / 4) ? 1 : 0;
      const noise = live.noise == null ? null : clamp(live.noise, MAX_HUD_NUMBER);
      const band = clamp(live.noiseBand, 2);
      const noiseLabel = noise == null ? "Noise: ?.?%" : `Noise: ${(noise / 10).toFixed(1)}%`;
      const hpImage = animated ? '<span class="hp hud-slot hud-text" role="img"></span>'
        : hudImage(`hp/${palette}/${hp}`, () => hpBox(art.hp[palette], hp), `HP: ${hp}`, "hp");
      const noiseImage = animated ? '<span class="noise-gauge hud-slot hud-text" role="img"></span>'
        : hudImage(`noise/${band}/${noise}`, () => noiseGauge(art, band, noise), noiseLabel, "noise-gauge");
      const level = finished ? 0 : clamp(live.hpBug, 4);
      const seconds = Math.round(HP_BUG_EVERY[level] / 30 * 100) / 100;
      const hpTip = tip(`${idPrefix}match-hp-${seat}`, level ? `HP Bug level ${level}: loses 1 HP every ${seconds} s` : "");
      vitals = (hpTip ? `<span class="hp-tip"${hpTip}>${hpImage}</span>` : hpImage) + (finished ? "" : noiseImage);
    }
    if (outcome != null) {
      const result = hudImage(`result/${outcome}`, () => art.ended.results[outcome],
        ["LOST", "WON!", "WON?", "D/C"][outcome], "match-result", Boolean(art?.ended));
      vitals += outcome === 3
        ? `<span class="disconnect-tip"${tip(`${idPrefix}match-disconnect-${seat}`, disconnectLabel(disconnectReason))}>${result}</span>`
        : result;
    }
    const name = esc(pl.name);
    const colorIndex = pl.firmwareColor;
    const color = Number.isInteger(colorIndex) && colorIndex >= 0 && colorIndex <= 15
      ? ` data-firmware-color="${colorIndex}"` : "";
    return `<div class="match-player ${seat}"><div class="vitals">${vitals}</div><div class="face">${portrait}</div><span class="player-name"${color} title="${name}">${name}</span></div>`;
  }

  function render(v, liveState, seconds, animated = false, idPrefix = "") {
    if (liveState) loadArt();
    const live = liveState?.live ?? [];
    const turn = clamp(liveState?.turn, 99) || (live.length > 0 ? 1 : 0);
    const turnLabel = turn ? `Turn ${turn}` : "Start!";
    const ended = Boolean(liveState?.endedAtMs);
    const finished = ended && !liveState.error;
    const [a, b] = liveState?.roundsWon ?? [];
    const blankBanner = '<span class="turn-banner"></span>';
    const endedArt = Boolean(art?.ended);
    let turnBanner = blankBanner;
    if (ended) {
      if (liveState.error) turnBanner = hudImage("end/error", () => art.ended.error, "ERROR", "turn-banner", endedArt);
      else if (liveState.disconnected) {
        const banner = hudImage("end/disconnect", () => art.ended.disconnect, "! D/C !", "turn-banner", endedArt);
        turnBanner = `<span class="disconnect-tip"${tip(`${idPrefix}match-disconnect`, disconnectLabel(liveState.disconnectReason))}>${banner}</span>`;
      }
      else if (b != null) turnBanner = a === b ? hudImage("end/draw", () => art.ended.draw, "DRAW!", "turn-banner", endedArt)
        : hudImage(`score/${a}/${b}`, () => finalScore(art.ended, a, b), `${a} - ${b}`, "turn-banner", endedArt);
    } else if (liveState) {
      turnBanner = hudImage(`turn/${turn}`, () => art.turns[turn], turnLabel, "turn-banner");
    }
    const [p1, p2] = v.players.map((pl, i) => player(pl, live[i], i === 0 ? "left" : "right", animated && !ended,
      ended ? resultKind(liveState, i) : null, finished, idPrefix, liveState?.disconnectReason));
    const score = liveState?.rounds > 1 && b != null && (!ended || liveState.disconnected || liveState.error)
      ? `<span class="match-score">${liveState.roundsWon.map((n) => clamp(n, 99)).join(" - ")}</span>` : "";
    const mods = esc(v.packages.mods.join(", "));
    const patches = v.packages.patches;
    const patchTip = tip(`${idPrefix}match-patches`, patches.length ? `Patches:\n${patches.join("\n")}` : "");
    const viewers = liveState?.viewers ?? 0;
    const time = animated ? '<time class="match-elapsed"></time>' : `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
    const status = ended ? endedStatus(liveState.startedAtMs, liveState.endedAtMs)
      : liveState ? `${time} · ${viewers} ${viewers === 1 ? "spectator" : "spectators"}` : "";
    const viewerTip = ended ? `${tip(`${idPrefix}match-ended-at`, `Ended ${new Date(liveState.endedAtMs).toISOString().slice(0, 16).replace("T", " ")} UTC`)} data-ended-at="${liveState.endedAtMs}"`
      : tip(`${idPrefix}match-viewers`, (liveState?.viewerNames ?? []).join("\n"));
    return `<div class="players">${p1}<div class="match-center">${turnBanner}<span class="vs">VS</span>${score}</div>${p2}</div>` +
      `<p class="match-game"${patchTip}><span class="match-game-name">${gameName}</span>${mods ? `<span class="match-mods">${mods}</span>` : ""}</p>` +
      `<p class="match-status"${viewerTip}>${status}</p>`;
  }
  return { render, hudAtlas };
}
