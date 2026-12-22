//! Debug tab: a replay's inputs played as this side's own in the next
//! matches, for trailer footage (see
//! [`sango_session::pvp::set_input_playback`]). Off at every launch.

use super::Message;
use crate::i18n::t;
use crate::session::format_tick;
use crate::ui::widgets;
use iced::{Alignment, Element, Length};
use std::sync::Arc;
use sweeten::widget::{column, row, text_input};
use unic_langid::LanguageIdentifier;

/// A replay picked for it: its players and their inputs.
pub struct Picked {
    path: std::path::PathBuf,
    names: [String; 2],
    /// The player who recorded it.
    local: u8,
    inputs: Vec<[sango_replay::stream::Input; 2]>,
}

impl std::fmt::Debug for Picked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picked")
            .field("path", &self.path)
            .field("ticks", &self.inputs.len())
            .finish()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Pick,
    Picked(Option<std::path::PathBuf>),
    Loaded(Result<Arc<Picked>, String>),
    Player(u8),
    From(String),
    To(String),
    Delay(String),
    On(bool),
}

/// The Debug tab's playback fields.
pub struct DebugPlayback {
    replay: Option<Arc<Picked>>,
    error: Option<String>,
    player: u8,
    from: String,
    to: String,
    delay: String,
    on: bool,
}

impl Default for DebugPlayback {
    fn default() -> Self {
        Self {
            replay: None,
            error: None,
            player: 1,
            from: String::new(),
            to: String::new(),
            delay: "10".to_owned(),
            on: false,
        }
    }
}

/// What the fields add up to.
struct Plan {
    /// Ticks of the replay, end exclusive.
    from: u32,
    to: u32,
    /// The match tick the first one goes in at.
    start: u32,
}

/// `h:mm:ss`, `m:ss` or plain seconds, as the replay's scrub bar shows
/// them, in ticks (60 a second).
fn parse_time(s: &str) -> Option<u32> {
    let mut secs = 0u32;
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    for (i, part) in parts.iter().enumerate() {
        let n: u32 = part.trim().parse().ok()?;
        if i > 0 && n >= 60 {
            return None;
        }
        secs = secs.checked_mul(60)?.checked_add(n)?;
    }
    secs.checked_mul(60)
}

impl DebugPlayback {
    fn plan(&self) -> Option<Plan> {
        let replay = self.replay.as_ref()?;
        let len = replay.inputs.len() as u32;
        let from = if self.from.trim().is_empty() { 0 } else { parse_time(&self.from)? };
        let to = if self.to.trim().is_empty() { len } else { parse_time(&self.to)?.min(len) };
        let delay: f32 = self.delay.trim().parse().ok().filter(|d: &f32| (0.0..=3600.0).contains(d))?;
        (from < to).then_some(Plan { from, to, start: (delay * 60.0).round() as u32 })
    }

    /// Hand the next matches what the fields say (nothing while off).
    fn apply(&self) {
        let playback = self.on.then(|| self.plan()).flatten().and_then(|plan| {
            let replay = self.replay.as_ref()?;
            let player = self.player as usize;
            let inputs = replay.inputs[plan.from as usize..plan.to as usize]
                .iter()
                .map(|row| sango_match::HostInput {
                    keys: row[player].keys as u32,
                    touch: row[player].touch.map(|(x, y)| (x as u16, y as u16)),
                })
                .collect();
            Some(sango_session::pvp::InputPlayback { inputs, start_tick: plan.start })
        });
        sango_session::pvp::set_input_playback(playback);
    }

    pub(super) fn update(&mut self, msg: Msg, replays_dir: std::path::PathBuf) -> iced::Task<Message> {
        match msg {
            Msg::Pick => {
                return iced::Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(&replays_dir)
                            .add_filter("Sango replay", &["sangoreplay"])
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::DebugPlayback(Msg::Picked(path)),
                );
            }
            Msg::Picked(None) => {}
            Msg::Picked(Some(path)) => {
                return iced::Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                            let replay = sango_replay::Replay::decode(file).map_err(|e| e.to_string())?;
                            let name = |i: u8| {
                                replay
                                    .metadata
                                    .side(i)
                                    .map(|s| s.nickname.clone())
                                    .filter(|n| !n.is_empty())
                                    .unwrap_or_else(|| format!("P{}", i + 1))
                            };
                            Ok(Arc::new(Picked {
                                names: [name(0), name(1)],
                                local: replay.local_player_index.min(1),
                                inputs: replay.inputs,
                                path,
                            }))
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    |loaded| Message::DebugPlayback(Msg::Loaded(loaded)),
                );
            }
            Msg::Loaded(Ok(picked)) => {
                // The recorder's opponent, the usual pick.
                self.player = 1 - picked.local;
                self.replay = Some(picked);
                self.error = None;
            }
            Msg::Loaded(Err(e)) => self.error = Some(e),
            Msg::Player(p) => self.player = p.min(1),
            Msg::From(s) => self.from = s,
            Msg::To(s) => self.to = s,
            Msg::Delay(s) => self.delay = s,
            Msg::On(on) => self.on = on,
        }
        self.apply();
        iced::Task::none()
    }

    pub(super) fn view<'a>(&'a self, lang: &'a LanguageIdentifier) -> Element<'a, Message> {
        use iced::widget::{checkbox, container, text};
        use lucide_icons::Icon;
        let picked = row![
            sango_ui::widgets::labeled_icon_button(
                Icon::FolderOpen,
                t!(lang, "debug-input-playback-pick"),
                Message::DebugPlayback(Msg::Pick),
                [6.0, 12.0],
                sango_ui::widgets::primary_button,
            ),
            text(match &self.replay {
                Some(r) => r.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                None => t!(lang, "debug-input-playback-none"),
            })
            .size(13),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let mut col = column![text(t!(lang, "debug-input-playback")).size(14), picked].spacing(8);
        if let Some(e) = &self.error {
            col = col.push(text(t!(lang, "debug-input-playback-load-failed", error = e.clone())).size(13));
        }
        if let Some(replay) = &self.replay {
            use widgets::Choice;
            let options: Vec<Choice<u8>> = (0..2u8)
                .map(|i| Choice::new(i, format!("{} (P{})", replay.names[i as usize], i + 1)))
                .collect();
            let selected = options.iter().find(|c| c.value == self.player).cloned();
            let field = |label: String, placeholder: String, value: &'a str, on: fn(String) -> Msg| {
                row![
                    text(label).size(13),
                    text_input(&placeholder, value)
                        .on_input(move |s| Message::DebugPlayback(on(s)))
                        .padding([4, 8])
                        .width(Length::Fixed(90.0))
                        .style(widgets::chunky_text_input),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            };
            let len = replay.inputs.len() as u32;
            col = col.push(
                row![
                    text(t!(lang, "debug-input-playback-whose")).size(13),
                    widgets::picker(options, selected, |c: Choice<u8>| Message::DebugPlayback(Msg::Player(c.value))),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
            col = col.push(
                row![
                    field(t!(lang, "debug-input-playback-from"), "0:00".to_owned(), &self.from, Msg::From),
                    field(t!(lang, "debug-input-playback-to"), format_tick(len), &self.to, Msg::To),
                    field(t!(lang, "debug-input-playback-delay"), "10".to_owned(), &self.delay, Msg::Delay),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            );
            let plan = self.plan();
            col = col.push(
                text(match &plan {
                    Some(p) => t!(
                        lang,
                        "debug-input-playback-plan",
                        seconds = format!("{:.1}", (p.to - p.from) as f32 / 60.0),
                        player = replay.names[self.player as usize].clone(),
                        from = format_tick(p.from),
                        to = format_tick(p.to),
                        delay = format!("{:.1}", p.start as f32 / 60.0)
                    ),
                    None => t!(lang, "debug-input-playback-bad-time", length = format_tick(len)),
                })
                .size(13),
            );
            let mut on = checkbox(self.on && plan.is_some()).label(t!(lang, "debug-input-playback-on"));
            if plan.is_some() {
                on = on.on_toggle(|on| Message::DebugPlayback(Msg::On(on)));
            }
            col = col.push(on);
        }
        col = col.push(text(t!(lang, "debug-input-playback-tip")).size(13));
        container(col).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_the_scrub_bar_writes_them() {
        assert_eq!(parse_time("10:56"), Some(656 * 60));
        assert_eq!(parse_time(" 1:02:03 "), Some(3723 * 60));
        assert_eq!(parse_time("45"), Some(45 * 60));
        assert_eq!(parse_time("1:60"), None);
        assert_eq!(parse_time("a:00"), None);
        assert_eq!(parse_time(""), None);
    }

    fn with_replay(ticks: usize) -> DebugPlayback {
        let mut d = DebugPlayback::default();
        d.replay = Some(Arc::new(Picked {
            path: "x.sangoreplay".into(),
            names: ["a".into(), "b".into()],
            local: 0,
            inputs: vec![Default::default(); ticks],
        }));
        d
    }

    #[test]
    fn the_range_stays_inside_the_replay() {
        let mut d = with_replay(60 * 100);
        d.from = "0:30".into();
        d.to = "5:00".into();
        let p = d.plan().unwrap();
        assert_eq!((p.from, p.to, p.start), (1800, 6000, 600));
        d.from = "2:00".into();
        assert!(d.plan().is_none());
        d.from.clear();
        d.delay = "x".into();
        assert!(d.plan().is_none());
    }
}
