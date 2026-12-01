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

export function makeLiveCard({ portraitsDir, noiseForms, gameName, esc }) {
  const hudPath = join(portraitsDir, "live-hud.json");
  let art = null;
  let modified = null;
  const images = new Map();
  const tip = (id, label) => label ? ` id="${id}" tabindex="0" data-tip="${esc(label)}"` : "";

  function loadArt() {
    const stamp = statSync(hudPath, { throwIfNoEntry: false })?.mtimeMs ?? null;
    if (modified === stamp) return art;
    modified = stamp;
    images.clear();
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

  function hudImage(key, make, label, cls) {
    if (!art) return `<span class="${cls} hud-text">${esc(label)}</span>`;
    let img = images.get(key);
    if (!img) {
      const { w, h, rgba } = make();
      img = { w, h, src: `data:image/png;base64,${encodePng(w, h, rgba).toString("base64")}` };
      images.set(key, img);
      if (images.size > 256) images.delete(images.keys().next().value);
    }
    return `<img class="${cls}" src="${img.src}" width="${img.w}" height="${img.h}" alt="${esc(label)}">`;
  }

  function player(pl, live, seat) {
    const form = noiseForms[pl.form ?? 0][1];
    const face = [form, "none"].find((name) => existsSync(join(portraitsDir, `${name}.png`)));
    const portrait = face ? `<img src="/portraits/${face}.png" width="40" height="48" alt="${esc(pl.noise ?? "")}" title="${esc(pl.noise ?? "")}">`
      : `<span class="face-space">${esc(pl.noise ?? "")}</span>`;
    let vitals = "";
    if (live) {
      const hp = clamp(live.hp, MAX_HUD_NUMBER);
      const palette = live.maxHp > 0 && live.hp < Math.floor(live.maxHp / 4) ? 1 : 0;
      const noise = live.noise == null ? null : clamp(live.noise, MAX_HUD_NUMBER);
      const band = clamp(live.noiseBand, 2);
      const noiseLabel = noise == null ? "Noise: ?.?%" : `Noise: ${(noise / 10).toFixed(1)}%`;
      const hpImage = hudImage(`hp/${palette}/${hp}`, () => hpBox(art.hp[palette], hp), `HP: ${hp}`, "hp");
      const level = clamp(live.hpBug, 4);
      const seconds = Math.round(HP_BUG_EVERY[level] / 30 * 100) / 100;
      const hpTip = tip(`match-hp-${seat}`, level ? `HP Bug level ${level}: loses 1 HP every ${seconds} s` : "");
      vitals = (hpTip ? `<span class="hp-tip"${hpTip}>${hpImage}</span>` : hpImage) +
        hudImage(`noise/${band}/${noise}`, () => noiseGauge(art, band, noise), noiseLabel, "noise-gauge");
    }
    const name = esc(pl.name);
    return `<div class="match-player ${seat}"><div class="vitals">${vitals}</div><div class="face">${portrait}</div><span class="player-name" title="${name}">${name}</span></div>`;
  }

  return function liveCard(v, liveState, seconds) {
    if (liveState) loadArt();
    const live = liveState?.live ?? [];
    const turn = clamp(liveState?.turn, 99) || (live.length > 0 ? 1 : 0);
    const turnLabel = turn ? `Turn ${turn}` : "Start!";
    const turnBanner = liveState ? hudImage(`turn/${turn}`, () => art.turns[turn], turnLabel, "turn-banner") : '<span class="turn-banner"></span>';
    const [p1, p2] = v.players.map((pl, i) => player(pl, live[i], i === 0 ? "left" : "right"));
    const score = liveState?.rounds > 1 && liveState.roundsWon?.length === 2
      ? `<span class="match-score">${liveState.roundsWon.map((n) => clamp(n, 99)).join(" - ")}</span>` : "";
    const mods = esc(v.packages.mods.join(", "));
    const patches = v.packages.patches;
    const patchTip = tip("match-patches", patches.length ? `Patches:\n${patches.join("\n")}` : "");
    const viewers = liveState?.viewers ?? 0;
    const time = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
    const status = liveState ? `${time} · ${viewers} ${viewers === 1 ? "spectator" : "spectators"}` : "";
    const viewerTip = tip("match-viewers", (liveState?.viewerNames ?? []).join("\n"));
    return `<div class="players">${p1}<div class="match-center">${turnBanner}<span class="vs">VS</span>${score}</div>${p2}</div>` +
      `<p class="match-game"${patchTip}><span class="match-game-name">${gameName}</span>${mods ? `<span class="match-mods">${mods}</span>` : ""}</p>` +
      `<p class="match-status"${viewerTip}>${status}</p>`;
  };
}
