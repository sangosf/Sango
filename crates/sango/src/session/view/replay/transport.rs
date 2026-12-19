//! The bar's transport row (play/pause, ticks, scrubber) and the line
//! naming who plays and whose view is where.

use super::*;

/// The replay transport: circular play/pause, current tick, scrubber,
/// total tick — pushed onto the strip in that order.
pub(super) fn replay_transport<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &State,
    controls: sweeten::widget::Row<'a, Message>,
    queued: usize,
    autoplay_queue: bool,
    pov: Element<'a, Message>,
) -> sweeten::widget::Row<'a, Message> {
    let total = r.total_ticks().max(1);
    let cur = playhead_tick(r, state);
    // The emu thread is paused for the duration of a scrub drag and
    // the seek chase that follows it, but when playback resumes on
    // landing the session is logically still *playing* — flipping the
    // button to "Play" mid-scrub reads as a stuck pause.
    let logically_playing = (state.scrub.preview.is_some() && state.scrub.resume) || r.seek_will_resume();
    let (play_pause_icon, play_pause_label, paused) = if r.is_paused() && !logically_playing {
        (Icon::Play, t!(lang, "playback-play"), true)
    } else {
        (Icon::Pause, t!(lang, "playback-pause"), false)
    };

    // Play/Pause is the transport's centerpiece — promote to
    // the primary-button style when paused (the affordance
    // the user is most likely looking for at rest) and keep
    // it neutral while playing. Either way it sits a notch
    // bigger than the other strip controls and is rendered
    // as a perfect circle (square padding + huge radius) so
    // it reads as a console transport button instead of a
    // generic pill.
    let base_style: fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style = if paused {
        // Paused keeps the one accent in the bar — Play is the
        // affordance the user is looking for at rest.
        widgets::primary_button
    } else {
        // Playing rides the same flat plate as the floating chips.
        telemetry_plate_button
    };
    let play_pause_style = move |theme: &iced::Theme, status: iced::widget::button::Status| {
        let mut style = base_style(theme, status);
        style.border.radius = 999.0.into();
        style
    };
    // Compact circle, a notch bigger than the chip buttons so it
    // still reads as the transport's centerpiece.
    let play_pause_btn = bar_tip(state.bar_menu_open, 
        button(
            iced::widget::container(play_pause_icon.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(play_pause_style)
        .on_press(Message::TogglePlay),
        widgets::tooltip_bubble(play_pause_label),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Tick readout, YouTube-style "cur / total" beside the play
    // button: monospaced + bumped one tier above caption so it reads
    // as digital-clock numerals, the current tick primary-tinted so
    // the eye picks it up as playback state.
    let tick_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().primary),
    };
    // Skip-to-next, immediately right of Play — it's transport, not a
    // display toggle, so it belongs in this cluster rather than out with
    // the chips. Icon only: the count is a detail, so it rides the
    // tooltip instead of putting a live number in the bar. Absent
    // entirely when nothing is queued.
    let skip_btn: Option<Element<'a, Message>> = (queued > 0).then(|| {
        bar_tip(state.bar_menu_open, 
            button(
                iced::widget::container(Icon::SkipForward.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
            )
            .padding(0)
            .width(iced::Length::Fixed(32.0))
            .height(iced::Length::Fixed(32.0))
            .style(telemetry_plate_button)
            .on_press(Message::SkipToQueued),
            widgets::tooltip_bubble(t!(lang, "replays-queue-up-next", n = queued as i64)),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    });
    // Autoplay toggle, right of the skip and shown with it: lit while a
    // finished replay hands over to the next queued one on its own.
    let autoplay_btn: Option<Element<'a, Message>> = (queued > 0).then(|| {
        bar_tip(state.bar_menu_open, 
            button(
                iced::widget::container(Icon::ListVideo.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
            )
            .padding(0)
            .width(iced::Length::Fixed(32.0))
            .height(iced::Length::Fixed(32.0))
            .style(lit_plate_button(autoplay_queue))
            .on_press(Message::ToggleQueueAutoplay),
            widgets::tooltip_bubble(t!(lang, "playback-queue-autoplay")),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    });
    let controls = controls.push(play_pause_btn);
    let controls = skip_btn
        .into_iter()
        .chain(autoplay_btn)
        .fold(controls, |c, b| c.push(b));
    controls
        .push(
            row![
                text(format_tick(cur))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(tick_style),
                text("/").size(14).style(widgets::muted_text_style),
                text(format_tick(total))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(widgets::muted_text_style),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .push(pov)
        // The chips ride the bar's right edge; the transport cluster
        // stays left, split apart by this filler.
        .push(iced::widget::space::horizontal())
}

/// Who plays, and whose view is where: P1's and P2's names, the side
/// shown on the main screen, the other one.
pub(super) struct Povs {
    pub p1: String,
    pub p2: String,
    pub main: String,
    pub other: String,
}

impl Povs {
    /// The main and other screens' names in the order they show: the
    /// other first when the main console comes second (right or under).
    pub(super) fn placed(self, main_second: bool) -> Self {
        if main_second {
            Self {
                main: self.other,
                other: self.main,
                ..self
            }
        } else {
            self
        }
    }
}

pub(super) fn povs(r: &ReplaySession) -> Povs {
    let (local, remote) = r.nicknames();
    let (p1, p2) = if r.local_player() == 0 { (local, remote) } else { (remote, local) };
    let (main, other) = if r.swap_perspective() { (remote, local) } else { (local, remote) };
    Povs {
        p1: p1.to_string(),
        p2: p2.to_string(),
        main: main.to_string(),
        other: other.to_string(),
    }
}

/// After the time in the bar: "| P1 vs P2 | " and whose view shows
/// where, by the opponent view (one screen: the current POV; stacked:
/// left and right, or up and down), as [`pov_stacking`] places them.
pub(super) fn pov_line<'a>(
    lang: &'a LanguageIdentifier,
    r: &ReplaySession,
    (view, main_second): (crate::config::OpponentView, bool),
) -> Element<'a, Message> {
    use crate::config::OpponentView as V;
    let p = povs(r).placed(main_second);
    let where_ = match view {
        V::Off | V::PictureInPicture => t!(lang, "playback-pov-current", name = p.main.as_str()),
        V::StackHorizontally => t!(lang, "playback-pov-left-right", left = p.main.as_str(), right = p.other.as_str()),
        V::StackVertically => t!(lang, "playback-pov-up-down", up = p.main.as_str(), down = p.other.as_str()),
    };
    let bar = || text("|").size(14).style(widgets::muted_text_style);
    row![
        bar(),
        text(t!(lang, "playback-pov-versus", a = p.p1.as_str(), b = p.p2.as_str()))
            .size(14)
            .style(widgets::muted_text_style)
            .wrapping(iced::advanced::text::Wrapping::None),
        bar(),
        text(where_)
            .size(14)
            .style(widgets::muted_text_style)
            .wrapping(iced::advanced::text::Wrapping::None),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}
