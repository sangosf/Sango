// Made-up matches for the page previews (/preview): every state a page
// can show, so its look can be checked without a real match. Their codes
// are fixed and never collide with a real one in practice (real codes
// are random). Nothing here is ever listed with the real matches.

const MIN = 60 * 1000;

/// A 26-character code from a word (the match id alphabet, a-z and 2-7).
const code = (word) => (word.replace(/[^a-z2-7]/g, "") + "a".repeat(26)).slice(0, 26);

const mod = { kind: "KIND_MOD", name: "sample_mod", version: "1.0.0", title: "Sample Mod" };
const patch = (title, version = "1.0.0") => ({ kind: "KIND_SANGO_PATCH", name: title.toLowerCase().replace(/\W+/g, "_"), version, title });
const player = (name, noiseForm, mods = []) => ({ name, noiseForm, mods });
const live = (hp, maxHp, noiseBand, noise, extra = {}) => ({ hp, maxHp, noiseBand, ...(noise == null ? {} : { noise }), ...extra });

/// The samples, with times from `now`: [code, what it shows, the match].
export function sampleMatches(now = Date.now()) {
  const base = (id, minutes, info, rest) => ({
    matchId: code(id),
    info: { game: "sf3", version: "0", rounds: 2, mods: [mod], ...info },
    startedAtMs: now - minutes * MIN,
    viewers: 0,
    viewerNames: [],
    roundsWon: [],
    live: [],
    turn: 0,
    ...rest,
  });
  const samples = [
    ["Ongoing: both Noise numbers shown, spectators, one round each", base("sampleongoing", 3, {
      players: [player("F-00", 10), player("Rival", 6)],
    }, {
      viewers: 3, viewerNames: ["Alice", "Bob"], roundsWon: [1, 1], turn: 4,
      live: [live(2710, 3400, 1, 1234), live(980, 3400, 2, 2470)],
    })],
    ["Ongoing: Noise hidden, both in the Custom Screen, first turn", base("samplehidden", 0.2, {
      players: [player("Hidden Noise", 2), player("Also Hidden", 9)],
    }, {
      turn: 1,
      live: [live(3400, 3400, 0, null, { customScreen: true }), live(3400, 3400, 1, null, { customScreen: true })],
    })],
    ["Ongoing: HP Bug draining, low HP, 1-round match", base("samplehpbug", 1.5, {
      rounds: 1, players: [player("Bugged", 4), player("Healthy", 7)],
    }, {
      viewers: 1, turn: 2,
      live: [live(120, 2000, 2, 3999, { hpBug: 3, hpBugCounter: 4 }), live(1500, 2000, 0, 300)],
    })],
    ["Ongoing: the longest names, wide characters, Patches, no Noise form", base("samplelongnames", 12, {
      players: [
        player("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef", null, [patch("Full Custom Screen without touch", "1.1.0"), patch("Mute battle music", "1.2.0")]),
        player("流星のロックマン三号流星のロックマン三号流星", 11, [patch("A Patch With A Very Long Title For Testing", "10.20.30")]),
      ],
      mods: [{ ...mod, title: "A Mod Whose Title Is Long Enough To Wrap Somewhere", version: "12.34.56" }],
    }, {
      viewers: 12, viewerNames: Array.from({ length: 12 }, (_, i) => `Spectator ${i + 1}`), roundsWon: [0, 1], turn: 7,
      live: [live(9999, 9999, 0, 0), live(1, 9999, 2, 9999)],
    })],
    ["Ongoing: no Mod (the plain game), no HP sent yet", base("samplenomod", 0.1, {
      mods: [], players: [player("Plain", 0), player("Game", 1)],
    }, {})],
    ["Ended: P1 won 2-1", base("sampleended", 9, {
      players: [player("Winner", 5), player("Loser", 8)],
    }, {
      endedAtMs: now - 1 * MIN, roundsWon: [2, 1], turn: 11,
      live: [live(640, 3400, 1, 900), live(0, 3400, 2, 2100)],
    })],
    ["Ended: P2 disconnected", base("sampledisconnect", 5, {
      players: [player("Stayed", 3), player("Left", 6)],
    }, {
      endedAtMs: now - 2 * MIN, roundsWon: [1, 0], turn: 5, disconnected: 2, disconnectReason: 1,
      live: [live(2000, 3400, 0, 400), live(1800, 3400, 0, 200)],
    })],
    ["Ended: an error ended it", base("sampleerror", 4, {
      players: [player("Error", 1), player("Match", 2)],
    }, {
      endedAtMs: now - 3 * MIN, turn: 3, error: "desync",
      live: [live(3400, 3400, 0, 0), live(3400, 3400, 0, 0)],
    })],
  ];
  return samples.map(([what, match]) => ({
    what,
    match: match.endedAtMs ? match : { ...match, maxHps: [0, 1].map((i) => match.live[i]?.maxHp || null) },
  }));
}

/// The code of an unknown match (the unavailable page) and a play link.
export const SAMPLE_UNKNOWN = code("sampleunknownmatch");
export const SAMPLE_PLAY = "sample-code";
