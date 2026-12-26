//! The Spectate tab: the public list of matches to watch, joining one
//! by its spectate link or code, and this player's spectator settings.
//! Every match can be watched by whoever has its spectate link; what
//! spectators see of a player's screens is that player's own choice,
//! set here.

use crate::config;
use crate::i18n::t;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING};
use crate::ui::widgets::{self, option_row, Choice};
use iced::widget::{button, container, scrollable, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use sango_net_protocol::control::SpectatorPreset;
use unic_langid::LanguageIdentifier;

/// One match in the public list, with what this library lacks to watch
/// it (empty: it can be watched).
#[derive(Debug, Clone)]
pub struct ListEntry {
    pub m: sango_spectate::proto::LiveMatch,
    pub missing: Vec<String>,
}

/// Where joining a match stands, for the line under the Watch button.
#[derive(Debug, Clone, Default)]
enum Joining {
    #[default]
    Idle,
    Joining,
    Failed(String),
}

/// The Spectate area's two tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    LiveMatches,
    Settings,
}

#[derive(Default)]
pub struct State {
    /// What is in the "spectate link or code" field.
    pub code_input: String,
    /// The public list, once fetched (or why it couldn't be).
    list: Option<Result<Vec<ListEntry>, String>>,
    joining: Joining,
    /// The tab shown.
    section: Section,
    /// The public match card whose copy confirmation is visible.
    copied_link: Option<String>,
    /// The Noise forms' portraits (0 none ... 11 Rogue), read from an SF3
    /// cart here once the list first comes; `None` until then (or with
    /// no SF3 cart). Each in colour and in grey (an ended match's loser).
    portraits: Option<Vec<Option<[iced::widget::image::Handle; 2]>>>,
    /// The HP box and Noise Gauge art, from the same cart.
    hud: Option<std::sync::Arc<sango_library::game::SpectateHud>>,
    /// The boxes' HP boxes and Noise Gauges as drawn, by what they show
    /// (kept while some box shows it).
    hud_pictures: std::collections::HashMap<HudPicture, iced::widget::image::Handle>,
    /// Each listed player's HP box as the battle screen would show it:
    /// the number rolling to each new HP and its colour, by match and
    /// player.
    hp_rolls: std::collections::HashMap<(String, usize), HpRoll>,
    /// When the rolls last took a step (while any moves).
    hp_frame: Option<std::time::Instant>,
    /// Sango's own random numbers for the Noise numbers' jitter.
    hud_random: u32,
}

/// How often the battle screen's HP box takes a step: every other video
/// frame, 30 a second (a 1 HP hit stays orange 8 steps, about 0.27 s,
/// in a recording of the game).
pub const HP_STEP: std::time::Duration = std::time::Duration::from_nanos(1_000_000_000 / 30);

/// A player's HP box as the battle screen runs it (RE notes
/// docs/hp_box.md): the shown number counts to the real HP by a
/// difference/8 + 4 a step; a timer of 8 steps, held while it counts,
/// keeps it green (up) or orange (down); low HP (under a quarter of max
/// HP) is orange whatever else. The list's HP comes about once a second,
/// so a second's changes roll as one.
#[derive(Debug, Clone, Copy)]
struct HpRoll {
    shown: i32,
    /// The HP the box counts to: the last reading.
    hp: i32,
    max_hp: u32,
    up: u8,
    down: u8,
    /// The Noise number its player shows (tenths of a percent): the last
    /// reading less the decay since ([`HpRoll::decay`]); and as the Noise
    /// Gauge draws it this step, jittered upwards ([`HpRoll::jitter`]).
    noise: Option<u32>,
    noise_shown: Option<u32>,
    /// The last reading's number, its player's Custom Screen open then
    /// (no decay), and the steps decayed since it changed.
    noise_read: Option<u32>,
    custom_screen: bool,
    noise_ahead: u32,
    /// A hidden number's question marks: which decimal (0 ?, 1 !, 2 ¿),
    /// stepped as the viewer's.
    noise_question: u8,
    ended: bool,
    /// The relay ended it: the box stays as it last stood, not max HP.
    error: bool,
}

/// How far past a changed reading the list decays a Noise number on its
/// own: about the longest wait for the next (players send about once a
/// second when something changed, the list asks every 2 s). Past it, a
/// pause the list can't see (a time-stop card) costs no more.
const NOISE_DECAY_AHEAD: u32 = 75;

/// How often a hidden number's question mark decimal changes, a step at
/// a time: as the viewer's (`NOISE_CHANGE_PERCENT` there).
const NOISE_QUESTION_CHANGE_PERCENT: u32 = 68;

/// Battle steps between an HP Bug's 1 HP losses by level, 1-4
/// (`kHpBugInterval`, RE notes docs/hp_bug_noise_jitter.md).
const HP_BUG_EVERY: [u32; 5] = [0, 30, 20, 15, 10];

impl HpRoll {
    fn new(p: &sango_spectate::proto::PlayerLive, ended: bool) -> Self {
        let mut roll = Self {
            shown: p.hp as i32,
            hp: p.hp as i32,
            max_hp: p.max_hp,
            up: 0,
            down: 0,
            noise: p.noise,
            noise_shown: p.noise,
            noise_read: p.noise,
            custom_screen: p.custom_screen,
            noise_ahead: 0,
            noise_question: 0,
            ended,
            error: false,
        };
        roll.set_noise(p, ended);
        roll
    }

    /// A new list: a reading that changed replaces the decayed number;
    /// the same one again lets the decay run on (to its limit).
    fn set_noise(&mut self, p: &sango_spectate::proto::PlayerLive, ended: bool) {
        self.ended = ended;
        self.custom_screen = p.custom_screen;
        if self.noise_read != p.noise {
            self.noise_read = p.noise;
            self.noise = p.noise;
            self.noise_shown = p.noise;
            self.noise_ahead = 0;
        }
    }

    /// One battle step of the Noise Gauge's decay (RE notes
    /// docs/noise_decay.md): above 50.0%, 0.1% (up to 200.0%) or 0.2%
    /// (above), never below 50.0%; none while the Custom Screen is open
    /// or the match is over. The game's 10-step hold after a gain isn't
    /// sent (at most 1% off, under the jitter); a time-stop card can't be
    /// seen: the next reading puts both right.
    fn decay(&mut self) {
        let Some(v) = self.noise else { return };
        if self.ended || self.custom_screen || v <= 500 || self.noise_ahead >= NOISE_DECAY_AHEAD {
            return;
        }
        self.noise_ahead += 1;
        let step = if v <= 2000 { 1 } else { 2 };
        self.noise = Some(v - step.min(v - 500));
    }

    /// The Noise number's jitter: still running (the match not over; a
    /// shown number under 999.9%, or a hidden one's question marks).
    fn jittering(&self) -> bool {
        !self.ended && self.noise.is_none_or(|v| v < 9999)
    }

    /// One battle step of the Noise Gauge's number (RE notes
    /// docs/hp_bug_noise_jitter.md): the true value plus 0.0-0.4 (0.0-0.3
    /// under 0.5%, 0.0-0.1 over 998.8%), each alike, carrying into the
    /// whole digits; 1 to 999.9. The game draws from its own random
    /// numbers, which nobody outside can know: Sango's stand in.
    fn jitter(&mut self, random: &mut u32) {
        if !self.jittering() {
            self.noise_shown = self.noise;
            return;
        }
        // xorshift32.
        let mut r = if *random == 0 { 0x9e37_79b9 } else { *random };
        r ^= r << 13;
        r ^= r >> 17;
        r ^= r << 5;
        *random = r;
        let Some(v) = self.noise else {
            // Hidden: the question marks' decimal, as the viewer's.
            if (r >> 8) % 100 < NOISE_QUESTION_CHANGE_PERCENT {
                self.noise_question = (self.noise_question + 1 + (r & 1) as u8) % 3;
            }
            return;
        };
        let range = if v < 5 {
            40
        } else if v > 9988 {
            20
        } else {
            50
        };
        self.noise_shown = Some((v + (r >> 1) % range / 10).clamp(1, 9999));
    }

    /// A new list: roll to the player's HP.
    fn update(&mut self, p: &sango_spectate::proto::PlayerLive, ended: bool) {
        self.hp = p.hp as i32;
        self.max_hp = p.max_hp;
        self.set_noise(p, ended);
    }

    /// One battle step: the box (`HpNumber_Roll`, [`HP_STEP`]), and the
    /// Noise number.
    fn step(&mut self, random: &mut u32) {
        self.decay();
        self.jitter(random);
        let diff = self.hp - self.shown;
        if diff < 0 {
            self.shown = (self.shown + diff / 8 - 4).max(self.hp);
            self.up = 0;
            self.down = 8;
        } else if diff > 0 {
            self.shown = (self.shown + diff / 8 + 4).min(self.hp);
            self.up = 8;
            self.down = 0;
        } else {
            self.up = self.up.saturating_sub(1);
            self.down = self.down.saturating_sub(1);
        }
    }

    fn moving(&self) -> bool {
        self.shown != self.hp || self.up > 0 || self.down > 0 || self.jittering()
    }

    /// The palette `HpBox_Draw` picks: low HP, then up, then down. Max
    /// HP 0 (an older Sango) is never low.
    fn palette(&self) -> u32 {
        let low = self.max_hp > 0 && (self.hp as u32) < self.max_hp / 4;
        if low {
            1
        } else if self.up > 0 {
            2
        } else if self.down > 0 {
            1
        } else {
            0
        }
    }

    /// The HP box this step; once the match ended, the player's max HP
    /// (their HP from an older Sango) in the normal colours; ended by the
    /// relay, as it last stood.
    fn picture(&self) -> HudPicture {
        if self.ended && !self.error {
            let hp = if self.max_hp > 0 { self.max_hp } else { self.hp.max(0) as u32 };
            return HudPicture::Hp(hp, 0);
        }
        HudPicture::Hp(self.shown.max(0) as u32, self.palette())
    }

    /// The Noise Gauge as drawn this step: the number jittered, or
    /// hidden, the ranges (`ranges`) or the question marks.
    fn noise_picture(&self, band: u32, hidden: sango_match::spectator::HiddenNoise) -> HudPicture {
        use sango_match::spectator::HiddenNoise;
        let band = band.min(2);
        match self.noise_shown {
            // The box's colour follows the decayed number (green under
            // 50%, orange under 200%, red); a hidden one keeps its
            // reading's.
            Some(v) => HudPicture::Noise(
                match self.noise.unwrap_or(v) {
                    0..500 => 0,
                    500..2000 => 1,
                    _ => 2,
                },
                Some(v),
                HiddenNoise::QuestionMarks,
                0,
            ),
            None if hidden == HiddenNoise::QuestionMarks => HudPicture::Noise(band, None, hidden, self.noise_question),
            None => HudPicture::Noise(band, None, hidden, 0),
        }
    }
}

/// What an HP box or Noise Gauge in the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum HudPicture {
    /// The shown number and the palette (0 normal, 1 orange, 2 green).
    Hp(u32, u32),
    /// Band (0 green, 1 orange, 2 red), the number (tenths of a percent)
    /// or none when its player hides it, and with none, what stands in
    /// its place (question marks with their decimal: 0 ?, 1 !, 2 ¿).
    Noise(u32, Option<u32>, sango_match::spectator::HiddenNoise, u8),
    /// The short turn banner, "TURN n".
    Turn(u32),
    /// An ended match's final score, "a - b" (P1, P2).
    Score(u32, u32),
    /// An ended match neither player won: the game's "DRAW!".
    Draw,
    /// Under an ended match's player's HP box: 0 "LOST", 1 "WON!", 2
    /// "WON?" (the other player disconnected), 3 "D/C" (this one did).
    Result(u8),
    /// A live match before its first turn: "START!".
    Start,
    /// A match the relay ended: "ERROR".
    Error,
    /// An ended match that ended by a disconnect: "! D/C !".
    Disconnect,
}

impl State {
    /// A `sango://spectate/<code>` link the OS handed over: fill the
    /// field with it.
    pub fn open_link(&mut self, code: &str) {
        self.code_input = crate::spectate_link::web_link(code);
    }

    pub fn set_list(&mut self, list: Result<Vec<ListEntry>, String>) {
        self.copied_link = self.copied_link.take().filter(|code| {
            list.as_ref().is_ok_and(|entries| {
                entries.iter().any(|entry| &entry.m.match_id == code && entry.m.ended_at_ms == 0)
            })
        });
        self.list = Some(list);
        // Each player's box rolls from what it showed to the new HP; a
        // player first seen shows theirs at once. Gone matches go.
        let mut rolls = std::collections::HashMap::new();
        for e in self.list.iter().flatten().flatten() {
            let ended = e.m.ended_at_ms > 0;
            for (i, p) in e.m.live.iter().enumerate() {
                let key = (e.m.match_id.clone(), i);
                let mut roll = match self.hp_rolls.remove(&key) {
                    Some(mut roll) => {
                        roll.update(p, ended);
                        roll
                    }
                    None => HpRoll::new(p, ended),
                };
                roll.error = ended && e.m.error;
                rolls.insert(key, roll);
            }
        }
        self.hp_rolls = rolls;
        if self.hp_rolling() {
            self.hp_frame.get_or_insert_with(std::time::Instant::now);
        }
        self.draw_hud();
    }

    /// Some HP box is rolling or coloured, or some Noise number
    /// jitters: step them at the battle's 30 steps a second
    /// ([`HP_STEP`]).
    pub fn hp_rolling(&self) -> bool {
        self.hp_rolls.values().any(HpRoll::moving)
    }

    /// The battle steps since the last one, taken.
    fn step_hp(&mut self) {
        const FRAME: std::time::Duration = HP_STEP;
        let now = std::time::Instant::now();
        let last = *self.hp_frame.get_or_insert(now);
        // A long stall (the window hidden) finishes the rolls at once.
        let frames = ((now - last).as_nanos() / FRAME.as_nanos()).min(600) as u32;
        for roll in self.hp_rolls.values_mut() {
            for _ in 0..frames {
                roll.step(&mut self.hud_random);
            }
        }
        self.hp_frame = if self.hp_rolling() { Some(last + FRAME * frames) } else { None };
        if frames > 0 {
            self.draw_hud();
        }
    }

    pub fn set_hud(&mut self, hud: std::sync::Arc<sango_library::game::SpectateHud>) {
        self.hud = Some(hud);
        self.draw_hud();
    }

    /// Draw the HP boxes and Noise Gauges the list's boxes show, keeping
    /// those already drawn.
    fn draw_hud(&mut self) {
        let Some(hud) = &self.hud else { return };
        let mut old = std::mem::take(&mut self.hud_pictures);
        let wanted = self
            .list
            .iter()
            .flatten()
            .flatten()
            .flat_map(|e| {
                e.m.live.iter().enumerate().filter_map(|(i, p)| Some((self.hp_rolls.get(&(e.m.match_id.clone(), i))?, p)))
            })
            // Both hidden styles: the setting may change while shown.
            .flat_map(|(roll, p)| {
                use sango_match::spectator::HiddenNoise as N;
                [N::QuestionMarks, N::Ranges, N::ColourOnly].map(|h| roll.noise_picture(p.noise_band, h))
            })
            .chain(self.hp_rolls.values().map(HpRoll::picture))
            .chain(self.list.iter().flatten().flatten().filter_map(top_banner))
            .chain((0..4).map(HudPicture::Result))
            .collect::<Vec<_>>();
        for key in wanted {
            if self.hud_pictures.contains_key(&key) {
                continue;
            }
            let handle = old.remove(&key).unwrap_or_else(|| {
                let (w, h, px) = match key {
                    HudPicture::Hp(hp, palette) => hud.hp(hp, palette),
                    HudPicture::Noise(band, noise, hidden, question) => hud.noise(band, noise, hidden, question),
                    HudPicture::Turn(turn) => hud.turn(turn),
                    HudPicture::Score(a, b) => hud.score(a, b),
                    HudPicture::Draw => hud.draw(),
                    HudPicture::Result(kind) => hud.result(kind),
                    HudPicture::Disconnect => hud.disconnect(),
                    HudPicture::Error => hud.error(),
                    HudPicture::Start => hud.start(),
                };
                iced::widget::image::Handle::from_rgba(w, h, px)
            });
            self.hud_pictures.insert(key, handle);
        }
    }

    pub fn has_portraits(&self) -> bool {
        self.portraits.is_some()
    }

    /// The Noise forms' portraits (RGBA8: width, height, pixels).
    pub fn set_portraits(&mut self, portraits: Vec<Option<(u32, u32, Vec<u8>)>>) {
        self.portraits = Some(
            portraits
                .into_iter()
                .map(|p| {
                    p.map(|(w, h, px)| {
                        // Luma (Rec. 601), alpha kept.
                        let grey: Vec<u8> = px
                            .chunks_exact(4)
                            .flat_map(|c| {
                                let y = ((299 * c[0] as u32 + 587 * c[1] as u32 + 114 * c[2] as u32 + 500) / 1000) as u8;
                                [y, y, y, c[3]]
                            })
                            .collect();
                        [
                            iced::widget::image::Handle::from_rgba(w, h, px),
                            iced::widget::image::Handle::from_rgba(w, h, grey),
                        ]
                    })
                })
                .collect(),
        );
    }

    pub fn watch_started(&mut self) {
        self.joining = Joining::Joining;
    }

    pub fn watch_opened(&mut self) {
        self.joining = Joining::Idle;
    }

    pub fn watch_failed(&mut self, why: String) {
        self.joining = Joining::Failed(why);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SetDontAllow(bool),
    SetPreset {
        with_password: bool,
        preset: SpectatorPreset,
    },
    /// An advanced toggle: show (or not) one item, to spectators without
    /// or with the password.
    SetShown { with_password: bool, item: u32, on: bool },
    /// Watching: what stands where a hidden Noise number would.
    SetHiddenNoise(sango_match::spectator::HiddenNoise),
    CodeChanged(String),
    /// Watch the match the link/code field names.
    WatchField,
    /// Watch a match from the list.
    WatchCode(String),
    Refresh,
    /// Show a tab.
    Section(Section),
    /// A list box's link button: that match's spectate link to the
    /// clipboard.
    CopyLink(String),
    /// The cursor left that list card's copy button.
    CopyLinkExited(String),
    /// Once a second while the tab shows: the boxes' running clocks.
    Tick,
    /// About every battle frame while an HP box rolls or is coloured.
    HpFrame,
}

/// What the app does with a message: settings go to the config (and
/// the lobby, if one is up), watching and the list are the app's; the
/// fields are the tab's own.
pub enum Effect {
    SetDontAllow(bool),
    SetPreset { with_password: bool, preset: SpectatorPreset },
    SetShown { with_password: bool, item: u32, on: bool },
    SetHiddenNoise(sango_match::spectator::HiddenNoise),
    Watch(String),
    Refresh,
    /// Put this on the clipboard.
    Copy(String),
}

impl State {
    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        match msg {
            Message::SetDontAllow(v) => Some(Effect::SetDontAllow(v)),
            Message::SetPreset { with_password, preset } => Some(Effect::SetPreset { with_password, preset }),
            Message::SetShown { with_password, item, on } => Some(Effect::SetShown { with_password, item, on }),
            Message::SetHiddenNoise(v) => Some(Effect::SetHiddenNoise(v)),
            Message::CodeChanged(s) => {
                self.code_input = s;
                None
            }
            Message::WatchField => crate::spectate_link::parse(&self.code_input).map(Effect::Watch),
            Message::WatchCode(code) => Some(Effect::Watch(code)),
            Message::Refresh => Some(Effect::Refresh),
            Message::Section(section) => {
                if self.section != section {
                    self.copied_link = None;
                }
                self.section = section;
                None
            }
            Message::CopyLink(code) => {
                let link = crate::spectate_link::web_link(&code);
                self.copied_link = Some(code);
                Some(Effect::Copy(link))
            }
            Message::CopyLinkExited(code) => {
                if self.copied_link.as_deref() == Some(code.as_str()) {
                    self.copied_link = None;
                }
                None
            }
            Message::Tick => None,
            Message::HpFrame => {
                self.step_hp();
                None
            }
        }
    }

    /// Settings content shared by the Spectate tab and the in-match dialog.
    pub fn settings_body<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
        let note = |s: String| text(s).size(TEXT_CAPTION).style(widgets::muted_text_style);
        // --- this player's settings ---
        let preset_label = |p: SpectatorPreset| match p {
            SpectatorPreset::ShowEverything => t!(lang, "spectate-show-everything"),
            SpectatorPreset::ShowHand => t!(lang, "spectate-show-hand"),
            SpectatorPreset::ShowNothing => t!(lang, "spectate-show-nothing"),
        };
        let options: Vec<Choice<SpectatorPreset>> = [
            SpectatorPreset::ShowNothing,
            SpectatorPreset::ShowHand,
            SpectatorPreset::ShowEverything,
        ]
        .into_iter()
        .map(|p| Choice::new(p, preset_label(p)))
        .collect();
        let shown = [config.spectate_shown(), config.spectate_password_shown()];
        // Each column's preset is the one its toggles match, if any.
        let picker = |with_password: bool| {
            let preset = crate::config::preset_of(shown[with_password as usize]);
            let selected = preset.and_then(|p| options.iter().find(|c| c.value == p).cloned());
            widgets::picker(options.clone(), selected, move |c: Choice<SpectatorPreset>| Message::SetPreset {
                with_password,
                preset: c.value,
            })
            // Ticks no preset matches.
            .placeholder(t!(lang, "spectate-preset-custom"))
            .width(Fill)
        };
        // A row of the two columns: Normal, With Password.
        const COLUMN: f32 = 190.0;
        let two_rows = |label: Element<'a, Message>, normal: Element<'a, Message>, password: Element<'a, Message>, height: Length| -> Element<'a, Message> {
            row![
                container(label).width(Fill),
                container(normal).width(COLUMN).center_x(COLUMN),
                container(password).width(COLUMN).center_x(COLUMN),
            ]
            .spacing(12)
            .padding([0, 10])
            .align_y(Alignment::Center)
            .width(Fill)
            .height(height)
            .into()
        };
        let two = |label: Element<'a, Message>, normal: Element<'a, Message>, password: Element<'a, Message>| two_rows(label, normal, password, Length::Fixed(40.0));
        use sango_match::spectator as item;
        // The items, in groups.
        let groups: [(&str, Vec<(u32, String)>); 4] = [
            ("spectate-group-misc", vec![(item::SETUP, t!(lang, "spectate-show-setup"))]),
            (
                "spectate-group-custom-screen",
                vec![
                    (item::CUSTOM_SCREEN, t!(lang, "spectate-show-custom-screen")),
                    (item::HAND_WHEN_DONE, t!(lang, "spectate-show-hand-when-done")),
                    (item::CUSTOM_DONE, t!(lang, "spectate-show-custom-done")),
                    (item::INPUTS_IN_CUSTOM, t!(lang, "spectate-show-inputs-in-custom")),
                ],
            ),
            (
                "spectate-group-card-bar",
                vec![
                    (item::HAND, t!(lang, "spectate-show-hand-cards")),
                    (item::HAND_COUNT, t!(lang, "spectate-show-hand-count")),
                    (item::CARD_CLASS, t!(lang, "spectate-show-card-class")),
                ],
            ),
            (
                "spectate-group-other",
                vec![
                    (item::NOISE_NUMBER, t!(lang, "spectate-show-noise-number")),
                    (item::LOCK_ON_TYPE, t!(lang, "spectate-show-lock-on-type")),
                    (item::LOCK_ON, t!(lang, "spectate-show-lock-on")),
                ],
            ),
        ];
        let heading = |icon: Icon, s: String| -> Element<'a, Message> {
            row![icon.widget().size(TEXT_BODY), text(s).size(TEXT_BODY)]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
        };
        let tip = container(
            row![
                Icon::Info.widget().size(TEXT_BODY),
                text(t!(lang, "spectate-presets-tip")).size(TEXT_BODY),
            ]
            .spacing(8),
        )
        .padding(iced::Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 10.0 })
        .width(Fill);
        let visibility_columns = two_rows(
            Space::new().into(),
            heading(Icon::Lock, t!(lang, "spectate-column-normal")),
            heading(Icon::LockOpen, t!(lang, "spectate-column-password")),
            Length::Shrink,
        );
        let presets = column![
            crate::tabs::settings::settings_group_heading(t!(lang, "spectate-group-presets")),
            two(
                text(t!(lang, "spectate-public-preset")).size(TEXT_BODY).into(),
                picker(false).into(),
                picker(true).into(),
            ),
        ];
        // The visibility columns apply to every group. Keep the labels
        // just above the first separator and its preset controls.
        let mut page = column![column![tip, column![visibility_columns, presets]].spacing(32)];
        for (group_key, toggles) in groups {
          let mut rows: Vec<Element<'a, Message>> = vec![];
          for (bit, label) in toggles {
            let cb = |with_password: bool| -> Element<'a, Message> {
                let s = shown[with_password as usize];
                let on = s & bit != 0;
                // Done with the Custom Screen always shows while the
                // Custom Screen does, or the cards when done; the inputs
                // on it while the Custom Screen does. With the password,
                // whatever everyone sees.
                let forced = (bit == item::CUSTOM_DONE && s & (item::CUSTOM_SCREEN | item::HAND_WHEN_DONE) != 0)
                    || (bit == item::INPUTS_IN_CUSTOM && s & item::CUSTOM_SCREEN != 0)
                    || (with_password && shown[0] & bit != 0);
                let mut cb = iced::widget::checkbox(on).size(TEXT_BODY).style(widgets::chunky_checkbox);
                if !forced {
                    cb = cb.on_toggle(move |on| Message::SetShown { with_password, item: bit, on });
                }
                cb.into()
            };
            rows.push(two(text(label).size(TEXT_BODY).into(), cb(false), cb(true)));
            // Revealing the setup in the lobby shows it to spectators too,
            // whatever this says.
            if bit == item::SETUP {
                rows.push(note(t!(lang, "spectate-setup-overridden")).into());
            }
            // What these show lives in the card bar's other items.
            if bit == item::HAND_WHEN_DONE {
                rows.push(note(t!(lang, "spectate-hand-when-done-needs")).into());
            }
            if bit == item::CARD_CLASS {
                rows.push(note(t!(lang, "spectate-card-class-needs")).into());
            }
          }
          if group_key == "spectate-group-other" {
              // One tick for the match, across both columns.
              rows.push(
                  row![
                      container(text(t!(lang, "spectate-dont-allow")).size(TEXT_BODY)).width(Fill),
                      container(
                          iced::widget::checkbox(config.spectate_dont_allow)
                              .on_toggle(Message::SetDontAllow)
                              .size(TEXT_BODY)
                              .style(widgets::chunky_checkbox),
                      )
                      .width(COLUMN * 2.0 + 12.0)
                      .center_x(COLUMN * 2.0 + 12.0),
                  ]
                  .spacing(12)
                  .padding([0, 10])
                  .align_y(Alignment::Center)
                  .width(Fill)
                  .height(40)
                  .into(),
              );
              rows.push(note(t!(lang, "spectate-dont-allow-tip")).into());
          }
          page = page.push(crate::tabs::settings::settings_group(crate::i18n::t(lang, group_key), rows));
        }
        // The viewer's own choices, for matches they watch.
        use sango_match::spectator::HiddenNoise;
        let hidden_noise_options: Vec<Choice<HiddenNoise>> = [
            (HiddenNoise::QuestionMarks, t!(lang, "spectate-hidden-noise-questions")),
            (HiddenNoise::Ranges, t!(lang, "spectate-hidden-noise-ranges")),
            (HiddenNoise::ColourOnly, t!(lang, "spectate-hidden-noise-colour")),
        ]
        .into_iter()
        .map(|(v, l)| Choice::new(v, l))
        .collect();
        let hidden_noise = config.spectate_hidden_noise();
        let hidden_noise_selected = hidden_noise_options.iter().find(|c| c.value == hidden_noise).cloned();
        page = page.push(crate::tabs::settings::settings_group(
            t!(lang, "spectate-group-when-spectating"),
            vec![
                option_row(
                    t!(lang, "spectate-hidden-noise"),
                    widgets::picker(hidden_noise_options, hidden_noise_selected, |c: Choice<HiddenNoise>| {
                        Message::SetHiddenNoise(c.value)
                    })
                    .width(Length::Fixed(240.0)),
                ),
                note(t!(lang, "spectate-hidden-noise-tip")).into(),
            ],
        ));
        page.spacing(24).into()
    }

    pub fn view<'a>(&'a self, lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
        let note = |s: String| text(s).size(TEXT_CAPTION).style(widgets::muted_text_style);
        let heading = |icon: Icon, s: String| {
            row![icon.widget().size(TEXT_HEADING), text(s).size(TEXT_HEADING)]
                .spacing(8)
                .align_y(Alignment::Center)
        };
        let joining = !matches!(self.joining, Joining::Idle | Joining::Failed(_));

        // --- watch by link or code ---
        let parsed = crate::spectate_link::parse(&self.code_input);
        let status: Option<Element<'a, Message>> = match &self.joining {
            Joining::Joining => Some(note(t!(lang, "spectate-watch-joining")).into()),
            Joining::Failed(why) => Some(
                text(t!(lang, "spectate-watch-failed", error = why.clone()))
                    .size(TEXT_CAPTION)
                    .style(widgets::danger_text_style)
                    .into(),
            ),
            // The tip speaks of the list: only beside it.
            Joining::Idle if self.code_input.trim().is_empty() => {
                (self.section == Section::LiveMatches).then(|| note(t!(lang, "spectate-watch-tip")).into())
            }
            Joining::Idle if parsed.is_some() => Some(note(t!(lang, "spectate-watch-ready")).into()),
            Joining::Idle => Some(
                text(t!(lang, "spectate-watch-not-a-code"))
                    .size(TEXT_CAPTION)
                    .style(widgets::danger_text_style)
                    .into(),
            ),
        };
        // The link field takes the slack beside Watch, as in the Play tab.
        const BAR_SIZE: f32 = 15.0;
        const BAR_PAD: [f32; 2] = [10.0, 16.0];
        const BAR_CTA_PAD: [f32; 2] = [10.0, 22.0];
        let mut watch_button = button(
            row![Icon::SatelliteDish.widget().size(BAR_SIZE), text(t!(lang, "spectate-watch-button")).size(BAR_SIZE)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding(BAR_CTA_PAD)
        .height(Length::Fixed(style::BAR_CONTROL_HEIGHT))
        .style(|theme: &iced::Theme, status| {
            crate::tabs::play::ready_button_style(theme, status, crate::tabs::play::ReadyPalette::Idle)
        });
        if parsed.is_some() && !joining {
            watch_button = watch_button.on_press(Message::WatchField);
        }
        let link_input = container(
            text_input(&t!(lang, "spectate-watch-placeholder"), &self.code_input)
                .on_input(Message::CodeChanged)
                .on_submit(Message::WatchField)
                .size(BAR_SIZE)
                .padding(BAR_PAD)
                .width(Length::Fill)
                .style(widgets::chunky_text_input),
        )
        .height(Length::Fixed(style::BAR_CONTROL_HEIGHT))
        .width(Fill);
        let bar = container(
            row![link_input, watch_button].spacing(10).align_y(Alignment::Center).padding([10, 8]),
        )
        .width(Fill)
        .style(widgets::hud_bar);
        let watch_hint = status.map(|s| container(s).padding([3.5, 12.0]).width(Fill));

        // --- the public list ---
        let refresh = widgets::icon_button_maybe(
            Icon::RefreshCw,
            t!(lang, "spectate-list-refresh"),
            Some(Message::Refresh),
            STANDARD_PADDING,
        );
        let mut list_col = column![row![
            heading(Icon::RadioTower, t!(lang, "spectate-list")),
            iced::widget::space::horizontal(),
            refresh
        ]
        .align_y(Alignment::Center)]
        .spacing(8);
        match &self.list {
            None => list_col = list_col.push(note(t!(lang, "spectate-list-loading"))),
            Some(Err(e)) => {
                list_col = list_col.push(
                    text(t!(lang, "spectate-list-failed", error = e.clone()))
                        .size(TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                )
            }
            Some(Ok(entries)) if entries.is_empty() => list_col = list_col.push(note(t!(lang, "spectate-list-empty"))),
            Some(Ok(entries)) => {
                // The boxes, as many to a row as fit.
                let portraits = self.portraits.as_deref();
                let hud = Hud {
                    pictures: &self.hud_pictures,
                    hp_rolls: &self.hp_rolls,
                    hidden_noise: config.spectate_hidden_noise(),
                };
                let mut boxes = row![].spacing(style::PANE_GAP);
                for e in entries {
                    let copied = self.copied_link.as_deref() == Some(e.m.match_id.as_str());
                    boxes = boxes.push(list_row(lang, e, joining, copied, portraits, &hud));
                }
                list_col = list_col.push(boxes.wrap().vertical_spacing(style::PANE_GAP));
            }
        }
        // The two tabs, as the Play area's.
        let tab = |icon: Icon, label: String, section: Section| {
            sango_ui::widgets::pill_tab(icon, Some(label), Message::Section(section), self.section == section, false)
        };
        let tabs = container(
            row![
                tab(Icon::Radio, t!(lang, "spectate-tab-live"), Section::LiveMatches),
                tab(Icon::SlidersHorizontal, t!(lang, "spectate-tab-settings"), Section::Settings),
            ]
            .spacing(2),
        )
        // As tall as the Play area's tab strip.
        .padding([4, 8])
        .width(Fill)
        .style(widgets::pane);
        let (body, pane_height) = match self.section {
            Section::LiveMatches => (list_col.into(), Length::Shrink),
            Section::Settings => (Self::settings_body(lang, config), Fill),
        };
        // Keep the frame and tabs outside the scroll viewport so the
        // pane has a visible bottom edge above the watch hint.
        let pane = container(
            scrollable(sango_ui::widgets::scroll_snap(container(body).padding(style::PANE_PADDING).width(Fill)))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(pane_height),
        )
        .width(Fill)
        .height(pane_height)
        .clip(true)
        .style(widgets::pane);
        // The hint below brings its own gap.
        let bottom = if watch_hint.is_some() { 0.0 } else { style::PANE_GAP };
        let content = column![tabs, pane]
            .spacing(style::PANE_GAP)
            .padding(iced::Padding { bottom, ..iced::Padding::new(style::PANE_GAP) })
            .width(Fill)
            .height(Fill);

        column![content].push(watch_hint).push(widgets::hud_scanline_bottom()).push(bar).width(Fill).into()
    }
}

/// A Noise form's portrait (40x48) beside a list box's players: whole
/// screen pixels per picture pixel, 1 up to 150% and 2 from 175% (as the
/// Brother screen's cards on the Brother tab).
const PORTRAIT_PIXELS: (u32, u32) = (40, 48);
fn portrait_size() -> (f32, f32) {
    game_pixels(PORTRAIT_PIXELS)
}
/// A picture of the game's this many pixels in the UI's size, as the
/// portraits.
fn game_pixels((w, h): (u32, u32)) -> (f32, f32) {
    let scale = widgets::pixel_scale();
    let times = if scale >= 1.75 - 1e-3 { 2.0 } else { 1.0 };
    let whole = |n: u32| (n as f32 * times).round() / scale;
    (whole(w), whole(h))
}
/// The HP box (48x18, with its shadow) and the Noise Gauge (48x17, the digits a row over
/// the box) as the battle screen shows them.
const HP_PIXELS: (u32, u32) = (48, 18);
const NOISE_PIXELS: (u32, u32) = (48, 17);
/// The short turn banner, "TURN n" ([`HudPicture::Turn`]).
const TURN_PIXELS: (u32, u32) = (88, 16);
/// The game's "DRAW!" banner's width ([`HudPicture::Draw`]).
const DRAW_WIDTH: u32 = 72;
/// "START!"'s width ([`HudPicture::Start`]).
const START_WIDTH: u32 = 80;
/// "ERROR"'s width ([`HudPicture::Error`]).
const ERROR_WIDTH: u32 = 72;
/// "! D/C !"'s width ([`HudPicture::Disconnect`]).
const DISCONNECT_WIDTH: u32 = 88;

/// The banner over VS's size in the game's pixels.
fn banner_pixels(key: Option<HudPicture>) -> (u32, u32) {
    let width = match key {
        Some(HudPicture::Score(a, b)) => sango_library::game::SpectateHud::score_width(a, b),
        Some(HudPicture::Draw) => DRAW_WIDTH,
        Some(HudPicture::Disconnect) => DISCONNECT_WIDTH,
        Some(HudPicture::Error) => ERROR_WIDTH,
        Some(HudPicture::Start) => START_WIDTH,
        _ => TURN_PIXELS.0,
    };
    (width, TURN_PIXELS.1)
}

/// What goes under an ended match's player `i`'s HP box (a
/// [`HudPicture::Result`] kind): who disconnected, else who won; none
/// for a draw, a disconnect nobody can be blamed for, or no score.
fn result_kind(e: &ListEntry, i: usize) -> Option<u8> {
    match (e.m.disconnected, &e.m.rounds_won[..]) {
        (1 | 2, _) => Some(if e.m.disconnected as usize == i + 1 { 3 } else { 2 }),
        (0, &[a, b]) if a != b => Some(((a > b) == (i == 0)) as u8),
        _ => None,
    }
}

/// The room a player's HP box and what's under it take beside their
/// portrait, the 4 px gap included; none where nothing shows there (an
/// ended match that never sent HP and has no result for them), so the
/// portrait stands alone. The portrait and the name under it are both
/// placed by this.
fn gauge_room(e: &ListEntry, i: usize) -> f32 {
    let finished = e.m.ended_at_ms > 0 && !e.m.error;
    if finished && e.m.live.get(i).is_none() && result_kind(e, i).is_none() {
        0.0
    } else {
        game_pixels(HP_PIXELS).0 + 4.0
    }
}

/// The banner over VS: a live match's turn (none before the first); an
/// ended one's final score, or DRAW! (none without a score).
fn top_banner(e: &ListEntry) -> Option<HudPicture> {
    if e.m.ended_at_ms == 0 {
        // TURN 1 once the players' HP and Noise come (the match plainly
        // runs, even before the turn does); before that, START!.
        return Some(match e.m.turn {
            0 if e.m.live.is_empty() => HudPicture::Start,
            0 => HudPicture::Turn(1),
            turn => HudPicture::Turn(turn),
        });
    }
    if e.m.error {
        return Some(HudPicture::Error);
    }
    if e.m.disconnected > 0 {
        return Some(HudPicture::Disconnect);
    }
    match e.m.rounds_won[..] {
        [a, b] if a == b => Some(HudPicture::Draw),
        [a, b] => Some(HudPicture::Score(a, b)),
        _ => None,
    }
}
/// "VS" between the players, under the turn banner.
const VS_SIZE: f32 = TEXT_HEADING * 1.2;
/// Its line height, in sizes (what centring it counts with).
const VS_LINE: f32 = 1.2;
/// A list box's width, at least; as many to a row as fit.
const CARD_WIDTH: f32 = 280.0;

/// A list box's width: [`CARD_WIDTH`], or wider when the game's pictures
/// are drawn 2x (175% UI zoom and up) and the players wouldn't fit
/// beside VS (the row would squeeze a portrait smaller).
/// The room between the players: the widest banner it may show while
/// live (the turn banner) or this one, whichever is wider, so the
/// players don't move when START! turns into TURN 1.
fn middle_width(banner: (u32, u32)) -> f32 {
    game_pixels(TURN_PIXELS).0.max(game_pixels(banner).0).max(VS_SIZE * 1.4)
}

/// How wide `s` is drawn at `size`, shaped as the text widget shapes it.
fn text_width(s: &str, size: f32) -> f32 {
    use iced::advanced::text::Paragraph as _;
    iced_graphics::text::Paragraph::with_text(iced::advanced::Text {
        content: s,
        bounds: iced::Size::INFINITE,
        size: size.into(),
        line_height: iced::advanced::text::LineHeight::default(),
        font: style::DEFAULT_FONT,
        align_x: iced::advanced::text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: iced::advanced::text::Shaping::default(),
        wrapping: iced::advanced::text::Wrapping::None,
    })
    .min_bounds()
    .width
}

/// A player's name as it fits in `room` (cut with "…" when it doesn't)
/// and its width; kept, since the list redraws often.
fn fit_name(name: &str, room: f32) -> (String, f32) {
    thread_local! {
        static FITTED: std::cell::RefCell<std::collections::HashMap<(String, u32), (String, f32)>> = Default::default();
    }
    let key = (name.to_string(), room.to_bits());
    if let Some(hit) = FITTED.with(|f| f.borrow().get(&key).cloned()) {
        return hit;
    }
    let whole = text_width(name, TEXT_BODY);
    let fitted = if whole <= room {
        (name.to_string(), whole)
    } else {
        // The most characters that fit with the "…".
        let chars: Vec<char> = name.chars().collect();
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let cut: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
            if text_width(&cut, TEXT_BODY) <= room {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let cut = chars[..lo].iter().collect::<String>().trim_end().to_string() + "…";
        let w = text_width(&cut, TEXT_BODY);
        (cut, w)
    };
    FITTED.with(|f| {
        let mut f = f.borrow_mut();
        if f.len() > 256 {
            f.clear();
        }
        f.insert(key, fitted.clone());
    });
    fitted
}

fn card_width(banner: (u32, u32)) -> f32 {
    let (hp, _) = game_pixels(HP_PIXELS);
    let (portrait, _) = portrait_size();
    // Each side: HP and Noise, 4, the portrait, and some air.
    let side = hp + 4.0 + portrait + 8.0;
    // Between them the turn banner, VS under it.
    let vs = middle_width(banner);
    // The box's padding (12 a side) and the row's spacing (8 twice).
    (24.0 + 16.0 + vs + 2.0 * side).max(CARD_WIDTH)
}

/// A player's HP Bug on hovering their HP box: its level and how fast
/// it drains, so a falling HP needs no guessing. The list doesn't drain
/// it itself (it can't see the game's pauses).
fn with_hp_bug<'a>(lang: &'a LanguageIdentifier, hp: Element<'a, Message>, level: u32) -> Element<'a, Message> {
    let every = HP_BUG_EVERY[level as usize] as f32 / 30.0;
    iced::widget::tooltip(
        hp,
        widgets::tooltip_bubble(t!(
            lang,
            "spectate-list-hp-bug",
            level = level,
            seconds = format!("{}", (every * 100.0).round() / 100.0)
        )),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4)
    .into()
}

fn with_disconnect_reason<'a>(
    lang: &'a LanguageIdentifier,
    picture: Element<'a, Message>,
    reason: i32,
) -> Element<'a, Message> {
    use sango_spectate::proto::DisconnectReason;

    let label = match DisconnectReason::try_from(reason) {
        Ok(DisconnectReason::Timeout) => t!(lang, "spectate-list-disconnect-timeout"),
        Ok(DisconnectReason::Quit) => t!(lang, "spectate-list-disconnect-quit"),
        _ => t!(lang, "spectate-list-disconnect-unknown"),
    };
    iced::widget::tooltip(picture, widgets::tooltip_bubble(label), iced::widget::tooltip::Position::Top)
        .gap(4)
        .into()
}

/// The list's HP boxes and Noise Gauges, drawn ([`State::draw_hud`]),
/// and the viewer's hidden Noise style.
struct Hud<'a> {
    pictures: &'a std::collections::HashMap<HudPicture, iced::widget::image::Handle>,
    hp_rolls: &'a std::collections::HashMap<(String, usize), HpRoll>,
    hidden_noise: sango_match::spectator::HiddenNoise,
}

/// One public match, as a box: each player's Noise form (from their
/// save) and name either side of "VS" (with the score in a match of more
/// than one round), their HP and Noise outside it as the battle screen
/// shows them (a Noise number its player hides: the box's colour and the
/// viewer's ranges or question marks), the game (not which version: that's each player's
/// own business) with its Mod under it and its Patches on hover, how
/// long it has run and who watches (on hover), the link to copy and
/// Watch; or, once it ended, how long ago. Greyed out, with what's
/// missing, when this library can't play it.
fn list_row<'a>(
    lang: &'a LanguageIdentifier,
    e: &'a ListEntry,
    joining: bool,
    copied: bool,
    portraits: Option<&'a [Option<[iced::widget::image::Handle; 2]>]>,
    hud: &Hud<'a>,
) -> Element<'a, Message> {
    use sango_spectate::proto::mod_entry::Kind;
    let info = e.m.info.clone().unwrap_or_default();
    let ended = e.m.ended_at_ms > 0;
    let can_watch = e.missing.is_empty() && !ended;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    // A picture of the game's, whole pixels; room for it when it isn't
    // there (no live HP and Noise yet, or from an older Sango).
    let picture = |key: Option<HudPicture>, pixels: (u32, u32)| -> Element<'a, Message> {
        let (w, h) = game_pixels(pixels);
        match key.and_then(|k| hud.pictures.get(&k)) {
            // On the screen's pixel grid: from a half-pixel spot a 1:1
            // picture loses a column and doubles another.
            Some(handle) => widgets::pixel_snap(
                iced::widget::image(handle.clone())
                    .width(w)
                    .height(h)
                    .filter_method(iced::widget::image::FilterMethod::Nearest),
            ),
            None => iced::widget::Space::new().width(w).height(h).into(),
        }
    };
    // A player's HP box over their Noise Gauge, on the outer side.
    let gauges = |i: usize| -> Element<'a, Message> {
        let live = e.m.live.get(i);
        let align = if i == 0 { Alignment::End } else { Alignment::Start };
        // An ended match that never sent HP: no height kept for it, so
        // what goes under it centres by the portrait.
        let gauges = if ended && live.is_none() {
            column![]
        } else {
            column![{
                let hp = picture(hud.hp_rolls.get(&(e.m.match_id.clone(), i)).map(HpRoll::picture), HP_PIXELS);
                match live.map(|p| p.hp_bug.min(4)).filter(|&level| level > 0 && !ended) {
                    Some(level) => with_hp_bug(lang, hp, level),
                    None => hp,
                }
            }]
        }
        // The HP box's shadow takes the gap a spacing would.
        .spacing(0)
        .align_x(align);
        // An ended match: the HP box (its max HP), and under it WON!,
        // LOST, D/C or WON?; with none, alone, centred.
        // Ended by the relay: as it last stood, Noise Gauge and all.
        if ended && !e.m.error {
            let Some(kind) = result_kind(e, i) else { return gauges.into() };
            let result = picture(
                Some(HudPicture::Result(kind)),
                (sango_library::game::SpectateHud::result_width(kind), TURN_PIXELS.1),
            );
            return gauges
                .push(if kind == 3 {
                    with_disconnect_reason(lang, result, e.m.disconnect_reason)
                } else {
                    result
                })
                .into();
        }
        gauges
            .push(picture(
                live.and_then(|p| Some(hud.hp_rolls.get(&(e.m.match_id.clone(), i))?.noise_picture(p.noise_band, hud.hidden_noise))),
                NOISE_PIXELS,
            ))
            .into()
    };
    // A player: portrait (No Noise's when the form isn't known) with the
    // name centred under it, HP and Noise on the outer side (centred on
    // the portrait); the whole centred between the box's edge and VS.
    let size = portrait_size();
    let name_h = TEXT_BODY * 1.3;
    // Each player's room: the box's inner width (its padding is 12 a
    // side) less VS's column and the row's two 8 px gaps, halved.
    let side_w = (card_width(banner_pixels(top_banner(e))) - 24.0 - 16.0 - middle_width(banner_pixels(top_banner(e)))) / 2.0;
    let player = |i: usize| -> Element<'a, Message> {
        let p = info.players.get(i);
        let form = p.and_then(|p| p.noise_form).unwrap_or(0) as usize;
        // The loser, or the one who disconnected, in grey.
        let lost = ended && !e.m.error && matches!(result_kind(e, i), Some(0 | 3));
        let face: Element<'a, Message> = match portraits
            .and_then(|f| f.get(form).or(f.first())?.as_ref())
            .map(|h| h[lost as usize].clone())
        {
            Some(handle) => widgets::pixel_snap(
                iced::widget::image(handle)
                    .width(size.0)
                    .height(size.1)
                    .filter_method(iced::widget::image::FilterMethod::Nearest),
            ),
            None => iced::widget::Space::new().width(size.0).height(size.1).into(),
        };
        // As wide as the HP box whatever shows (D/C is narrower), so the
        // portraits stand in the same spot in every box.
        let room = gauge_room(e, i);
        let gauges = container(gauges(i))
            .width((room - 4.0).max(0.0))
            .height(size.1)
            .align_x(if i == 0 { Alignment::End } else { Alignment::Start })
            .align_y(Alignment::Center);
        let block = if i == 0 { row![gauges, face] } else { row![face, gauges] };
        let gap = if room > 0.0 { 4 } else { 0 };
        let block = container(block.spacing(gap).align_y(Alignment::Start)).width(side_w).align_x(Alignment::Center);
        // Room for the name, drawn over the whole row (`names` below).
        column![block, Space::new().height(name_h)].spacing(4).into()
    };
    // The score under VS in a match of more than one round (an ended
    // match's is its banner, but a disconnect's banner says that: its
    // score stays here).
    let score = (info.rounds > 1 && e.m.rounds_won.len() == 2 && (!ended || e.m.disconnected > 0 || e.m.error))
        .then(|| format!("{} - {}", e.m.rounds_won[0], e.m.rounds_won[1]));
    // The names under the portraits, as the web card: each centred on
    // its portrait, reaching toward VS until a character's width before
    // the card's middle (two between the names; before the score instead
    // where one shows, level with them), as far out the other way, and
    // cut with "…" past that. Never wider than the card (a long one used
    // to push P2's HP box out of it).
    let names = {
        let inner = 2.0 * side_w + 16.0 + middle_width(banner_pixels(top_banner(e)));
        let ch = text_width("0", TEXT_BODY);
        let score_half = score.as_deref().map_or(0.0, |s| text_width(s, TEXT_CAPTION) / 2.0);
        let centre = |i: usize| {
            // The HP box (and what's under it) on the outer side.
            let gauges_w = gauge_room(e, i);
            let left = (side_w - (gauges_w + size.0)) / 2.0;
            if i == 0 { left + gauges_w + size.0 / 2.0 } else { inner - side_w + left + size.0 / 2.0 }
        };
        let placed: Vec<(String, f32, f32)> = (0..2)
            .map(|i| {
                let c = centre(i);
                let half = ((inner / 2.0 - c).abs() - ch - score_half).max(0.0);
                let name = info.players.get(i).map(|p| p.name.as_str()).unwrap_or_default();
                let (name, w) = fit_name(name, 2.0 * half);
                (name, w, (c - w / 2.0).max(0.0))
            })
            .collect();
        let [(n1, w1, x1), (n2, w2, x2)] = <[_; 2]>::try_from(placed).ok().unwrap();
        let name = |n: String, w: f32| text(n).size(TEXT_BODY).width(w + 1.0).wrapping(iced::widget::text::Wrapping::None);
        container(row![
            Space::new().width(x1),
            name(n1, w1),
            Space::new().width((x2 - x1 - w1 - 1.0).max(0.0)),
            name(n2, w2),
        ])
        .width(inner)
        .clip(true)
    };
    // The turn banner level with the portraits' tops (its room kept
    // before the first turn, so nothing moves), and under it "VS" and
    // the score in a match of more than one round, in the portraits'
    // height that's left.
    // An ended match: its final score, DRAW! or DISCONNECT there instead.
    let banner_key = top_banner(e);
    let banner = picture(banner_key, banner_pixels(banner_key));
    let banner = if matches!(banner_key, Some(HudPicture::Disconnect)) {
        with_disconnect_reason(lang, banner, e.m.disconnect_reason)
    } else {
        banner
    };
    // VS centred in the portraits' room under the banner, the same spot
    // with a score or without; the score right under it.
    let vs_top = ((size.1 - game_pixels(TURN_PIXELS).1 - VS_SIZE * VS_LINE) / 2.0).max(0.0);
    let mut vs = column![
        banner,
        iced::widget::Space::new().height(vs_top),
        text("VS").size(VS_SIZE).line_height(VS_LINE),
    ]
    .width(middle_width(banner_pixels(banner_key)))
    .align_x(Alignment::Center);
    if let Some(score) = score {
        vs = vs.push(text(score).size(TEXT_CAPTION));
    }

    // The game, its Mod under it, its Patches on hover.
    let game_name = sango_library::game::family_display_name(lang, &info.game);
    // A Sango package's own kind where this library knows it (an older
    // Sango sends Patches as Mods), else as sent.
    let is_mod = |m: &sango_spectate::proto::ModEntry| {
        let known = m
            .version
            .parse()
            .ok()
            .and_then(|v| sango_library::mods::find(&m.name, &v))
            .map(|p| p.manifest.kind == sango_library::mods::Kind::Mod);
        known.unwrap_or(m.kind == Kind::Mod as i32)
    };
    // A package by its title: this Sango's own where it has it, else the
    // one the sender gave (newer Sangos), else its id.
    let label = |m: &sango_spectate::proto::ModEntry| {
        let local = m
            .version
            .parse()
            .ok()
            .and_then(|v| sango_library::mods::find(&m.name, &v))
            .map(|p| crate::tabs::patches::package_title(lang, &p));
        let title = local.unwrap_or_else(|| if m.title.trim().is_empty() { m.name.clone() } else { m.title.clone() });
        format!("{title} {}", m.version)
    };
    let mods: Vec<String> = info.mods.iter().filter(|m| is_mod(m)).map(label).collect();
    let patch_names = |mods: &[sango_spectate::proto::ModEntry]| -> Vec<String> {
        mods.iter().filter(|m| !is_mod(m)).map(label).collect()
    };
    // Each player's own Patches, under their name; from an older Sango,
    // which sends the match's only, those.
    let per_player = info.players.iter().any(|p| !p.mods.is_empty());
    let patches: Vec<String> = if per_player {
        info.players
            .iter()
            .filter_map(|p| {
                let names = patch_names(&p.mods);
                (!names.is_empty()).then(|| format!("{}: {}", p.name, names.join(", ")))
            })
            .collect()
    } else {
        patch_names(&info.mods)
    };
    let mut game = column![text(game_name).size(TEXT_BODY)].spacing(0);
    if !mods.is_empty() {
        game = game.push(text(mods.join(", ")).size(TEXT_CAPTION).style(widgets::muted_text_style));
    }
    let game: Element<'a, Message> = if patches.is_empty() {
        game.into()
    } else {
        iced::widget::tooltip(
            game,
            widgets::tooltip_bubble(t!(lang, "spectate-list-patches", patches = patches.join("\n"))),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    };

    // How long it has run and who watches; or how long ago it ended.
    let status: Element<'a, Message> = if ended {
        // How long it lasted as a length (5m06s), not a clock time; how
        // long ago in the largest whole unit; when, on hover, in this
        // computer's time.
        let lasted = e.m.ended_at_ms.saturating_sub(e.m.started_at_ms) / 1000;
        let length = if lasted >= 3600 {
            format!("{}h{:02}m{:02}s", lasted / 3600, lasted / 60 % 60, lasted % 60)
        } else {
            format!("{}m{:02}s", lasted / 60, lasted % 60)
        };
        let minutes = now_ms.saturating_sub(e.m.ended_at_ms) / 60_000;
        let ago = match minutes {
            0 => t!(lang, "spectate-list-ago-now"),
            1..60 => t!(lang, "spectate-list-ago-minutes", n = minutes),
            60..1440 => t!(lang, "spectate-list-ago-hours", n = minutes / 60),
            _ => t!(lang, "spectate-list-ago-days", n = minutes / 1440),
        };
        let line = text(t!(lang, "spectate-list-ended", time = length, ago = ago))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style);
        let when = std::time::UNIX_EPOCH
            .checked_add(std::time::Duration::from_millis(e.m.ended_at_ms))
            .map(|time| chrono::DateTime::<chrono::Local>::from(time).format("%Y-%m-%d %H:%M").to_string());
        match when {
            Some(when) => iced::widget::tooltip(
                line,
                widgets::tooltip_bubble(t!(lang, "spectate-list-ended-at", when = when)),
                iced::widget::tooltip::Position::Top,
            )
            .gap(4)
            .into(),
            None => line.into(),
        }
    } else {
        let secs = now_ms.saturating_sub(e.m.started_at_ms) / 1000;
        let line = text(t!(
            lang,
            "spectate-list-running",
            time = format!("{}:{:02}", secs / 60, secs % 60),
            viewers = e.m.viewers
        ))
        .size(TEXT_CAPTION)
        .style(widgets::muted_text_style);
        if e.m.viewer_names.is_empty() {
            line.into()
        } else {
            iced::widget::tooltip(
                line,
                widgets::tooltip_bubble(e.m.viewer_names.join("\n")),
                iced::widget::tooltip::Position::Top,
            )
            .gap(4)
            .into()
        }
    };
    let copy_tip = if copied && !ended {
        t!(lang, "copied")
    } else {
        t!(lang, "spectate-list-copy-link")
    };
    let copy = widgets::icon_button_maybe(
        Icon::Link,
        copy_tip,
        (!ended).then(|| Message::CopyLink(e.m.match_id.clone())),
        STANDARD_PADDING,
    );
    let copy = iced::widget::mouse_area(copy).on_exit(Message::CopyLinkExited(e.m.match_id.clone()));
    let mut watch = button(
        row![Icon::Play.widget().size(TEXT_BODY), text(t!(lang, "spectate-watch-button")).size(TEXT_BODY)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding(STANDARD_PADDING)
    .style(widgets::primary_button);
    if can_watch && !joining {
        watch = watch.on_press(Message::WatchCode(e.m.match_id.clone()));
    }

    let mut card = column![
        iced::widget::stack![
            row![player(0), vs, player(1)].spacing(8).align_y(Alignment::Start),
            column![Space::new().height(size.1 + 4.0), names],
        ],
        // The link to copy beside the game, over Watch, to keep the box
        // narrow and low.
        row![container(game).width(Fill), copy].spacing(8).align_y(Alignment::Center),
        row![container(status).width(Fill), watch].spacing(8).align_y(Alignment::Center),
    ]
    .spacing(10);
    if !e.missing.is_empty() && !ended {
        card = card.push(
            text(t!(lang, "spectate-list-missing", missing = e.missing.join(", ")))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style),
        );
    }
    // As the Brother tab's cards.
    container(card).padding([8.0, 12.0]).width(card_width(banner_pixels(banner_key))).style(widgets::pane).into()
}

#[cfg(test)]
mod localization_tests {
    use super::*;
    use iced::advanced::{layout, widget::Tree, Layout};
    use iced::{Pixels, Size};

    #[test]
    fn spectator_settings_lay_out_for_each_language() {
        {
            let mut fonts = iced_graphics::text::font_system().write().unwrap();
            for bytes in [
                crate::FONT_NOTO_SANS,
                crate::FONT_NOTO_SANS_JP,
                crate::FONT_NOTO_SANS_SC,
                crate::FONT_NOTO_SANS_TC,
                lucide_icons::LUCIDE_FONT_BYTES,
            ] {
                fonts.load_font(std::borrow::Cow::Borrowed(bytes));
            }
        }
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            crate::ui::style::DEFAULT_FONT,
            Pixels(16.0),
        ));
        fn node_count(node: &layout::Node) -> usize {
            1 + node.children().iter().map(node_count).sum::<usize>()
        }

        let config = crate::config::Config::default();
        for width in [768.0, 960.0, 1536.0] {
            let mut reference_count = None;
            for lang in crate::i18n::SUPPORTED_LANGS {
                let mut view = State::settings_body(lang, &config);
                let mut tree = Tree::new(view.as_widget());
                let limits = layout::Limits::new(Size::ZERO, Size::new(width, 1080.0));
                let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
                let area = Layout::new(&node).bounds();
                assert!(area.width <= width + 1.0 && area.height > 0.0, "{lang}: {area:?}");
                let count = node_count(&node);
                assert_eq!(
                    count,
                    *reference_count.get_or_insert(count),
                    "{lang} at width {width}: the settings widget count changed"
                );
            }
        }
    }
}

#[cfg(test)]
mod match_box_tests {
    use super::*;
    use iced::advanced::{layout, widget::Tree, Layout};
    use iced::{Pixels, Size};
    use sango_spectate::proto::{LiveMatch, MatchInfo, Player, PlayerLive};

    fn leaves(at: Layout<'_>, found: &mut Vec<iced::Rectangle>) {
        if at.children().next().is_none() {
            found.push(at.bounds());
        }
        at.children().for_each(|child| leaves(child, found));
    }

    /// Whatever shows beside the portraits, each name is centred under
    /// its own: a match that ended by a disconnect before any HP came
    /// (WON? and D/C alone) had them off to the outer side.
    #[test]
    fn names_are_centred_under_the_portraits() {
        iced_graphics::text::font_system()
            .write()
            .unwrap()
            .load_font(std::borrow::Cow::Borrowed(crate::FONT_NOTO_SANS));
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(style::DEFAULT_FONT, Pixels(16.0)));
        let lang = &crate::i18n::SUPPORTED_LANGS[0];
        let names = ["F-00", "Geo"];
        let live = vec![PlayerLive { hp: 100, max_hp: 100, ..Default::default() }; 2];
        let game = |ended: bool, live: &[PlayerLive]| LiveMatch {
            match_id: "m".into(),
            info: Some(MatchInfo {
                players: names.map(|name| Player { name: name.into(), ..Default::default() }).to_vec(),
                ..Default::default()
            }),
            ended_at_ms: ended as u64,
            live: live.to_vec(),
            ..Default::default()
        };
        let cases = [
            ("live, before HP", game(false, &[])),
            ("live", game(false, &live)),
            ("ended, no result", game(true, &[])),
            ("ended, HP only", game(true, &live)),
            ("P1 disconnected before HP", LiveMatch { disconnected: 1, ..game(true, &[]) }),
            ("P2 disconnected before HP", LiveMatch { disconnected: 2, ..game(true, &[]) }),
            ("P2 disconnected", LiveMatch { disconnected: 2, ..game(true, &live) }),
            ("won before HP", LiveMatch { rounds_won: vec![1, 0], ..game(true, &[]) }),
            ("error before HP", LiveMatch { error: true, ..game(true, &[]) }),
        ];
        let (pictures, hp_rolls) = Default::default();
        let hud = Hud { pictures: &pictures, hp_rolls: &hp_rolls, hidden_noise: Default::default() };
        for (case, m) in cases {
            let entry = ListEntry { m, missing: Vec::new() };
            let mut view = list_row(lang, &entry, false, false, None, &hud);
            let mut tree = Tree::new(view.as_widget());
            let limits = layout::Limits::new(Size::ZERO, Size::new(1000.0, 1000.0));
            let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
            let mut found = Vec::new();
            leaves(Layout::new(&node), &mut found);

            let (w, h) = portrait_size();
            let faces: Vec<_> = found.iter().filter(|r| (r.width - w).abs() < 0.01 && (r.height - h).abs() < 0.01).collect();
            assert_eq!(faces.len(), 2, "{case}: {found:?}");
            for (face, name) in faces.iter().zip(names) {
                let width = text_width(name, TEXT_BODY);
                let shown = found
                    .iter()
                    .find(|r| (r.width - width - 1.0).abs() < 0.01 && r.y >= face.y + face.height)
                    .unwrap_or_else(|| panic!("{case}: no name {name} in {found:?}"));
                let off = shown.x + width / 2.0 - face.center_x();
                assert!(off.abs() < 0.6, "{case}: {name} is {off} px off its portrait");
            }
        }
    }
}
