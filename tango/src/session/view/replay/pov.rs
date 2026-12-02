//! Whose view is where: a small card over a replay (or a live match
//! being watched) naming the player on each screen, which the viewer can
//! drag around and resize. It reads as the opponent view lays the screens out: one
//! screen (off, picture-in-picture) names the current POV large and the
//! opponent small; stacked, the left and right (or top and bottom)
//! players. Where it is lives in the config (`replay_pov_place`).

use super::*;
use crate::config::PadPlace;
use sweeten::widget::column;
use crate::session::update::replay::PadPress;

/// The margin its default spot (top left) keeps from the pane's edges.
const MARGIN: f32 = 12.0;

/// The input display's drags carry a slot: the pads are 0 and 1, this
/// card is this one.
pub(crate) const POV_SLOT: usize = 2;

#[derive(Clone, Copy)]
enum PovInk {
    Default,
    Muted,
    Player(Option<u8>),
}

pub(super) struct PovLabel {
    text: String,
    arrow: Option<Icon>,
    ink: PovInk,
}

impl PovLabel {
    pub(super) fn widget<'a>(&self, size: f32) -> Element<'a, Message> {
        let ink = self.ink;
        let style = move |theme: &iced::Theme| match ink {
            PovInk::Default => iced::widget::text::Style::default(),
            PovInk::Muted => widgets::muted_text_style(theme),
            PovInk::Player(index) => iced::widget::text::Style {
                color: Some(crate::ui::theme::player_color(theme, index)),
            },
        };
        let label = text(self.text.clone()).size(size).wrapping(iced::advanced::text::Wrapping::None).style(style);
        match self.arrow {
            Some(arrow) => row![arrow.widget().size(size).style(style), label]
                .spacing(size * 0.3)
                .align_y(Alignment::Center)
                .into(),
            None => label.into(),
        }
    }

    fn estimated_width(&self, size: f32) -> f32 {
        self.text.chars().count() as f32 * size * 0.62 + if self.arrow.is_some() { size * 1.3 } else { 0.0 }
    }
}

pub(super) fn live_pov_labels(
    lang: &LanguageIdentifier,
    p: &Povs,
    view: crate::config::OpponentView,
    colors: [Option<u8>; 2],
) -> [PovLabel; 2] {
    use crate::config::OpponentView as V;
    let player = |text, arrow, seat: usize| PovLabel { text, arrow, ink: PovInk::Player(colors[seat]) };
    let (main, other) = (p.main_seat, 1 - p.main_seat);
    match view {
        // On the main player's battlefield, they are the lower player.
        V::Off | V::PictureInPicture => [
            player(p.other.clone(), Some(Icon::ArrowUp), other),
            player(p.main.clone(), Some(Icon::ArrowDown), main),
        ],
        V::StackHorizontally => [
            player(t!(lang, "playback-pov-left", name = p.main.as_str()), None, main),
            player(t!(lang, "playback-pov-right", name = p.other.as_str()), None, other),
        ],
        V::StackVertically => [
            player(t!(lang, "playback-pov-up", name = p.main.as_str()), None, main),
            player(t!(lang, "playback-pov-down", name = p.other.as_str()), None, other),
        ],
    }
}

pub(super) fn pov_overlay<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    shown: bool,
    place: Option<PadPlace>,
    view: crate::config::OpponentView,
) -> Option<Element<'a, Message>> {
    use crate::config::OpponentView as V;
    if !shown {
        return None;
    }
    let p = povs(r);
    let big = matches!(view, V::Off | V::PictureInPicture);
    let [first, second] = if let Some(live) = state.live.as_ref() {
        live_pov_labels(lang, &p, view, live.status.firmware_colors())
    } else {
        let [first, second] = match view {
            V::Off | V::PictureInPicture => [
                t!(lang, "playback-pov-opponent", name = p.other.as_str()),
                t!(lang, "playback-pov-current", name = p.main.as_str()),
            ],
            V::StackHorizontally => [
                t!(lang, "playback-pov-left", name = p.main.as_str()),
                t!(lang, "playback-pov-right", name = p.other.as_str()),
            ],
            V::StackVertically => [
                t!(lang, "playback-pov-up", name = p.main.as_str()),
                t!(lang, "playback-pov-down", name = p.other.as_str()),
            ],
        };
        let label = |text, ink| PovLabel { text, arrow: None, ink };
        [label(first, if big { PovInk::Muted } else { PovInk::Default }), label(second, PovInk::Default)]
    };
    // Its size at scale 1, for keeping it whole inside the pane and
    // starting a drag from: the longer line at its size, the two lines
    // and the padding.
    let (small, large) = (TEXT_CAPTION, if big { TEXT_BODY + 3.0 } else { TEXT_CAPTION });
    // A little over the font's average glyph, so no line spills out.
    let (cw1, ch1) = (
        first.estimated_width(small).max(second.estimated_width(large)) + 28.0,
        small * 1.3 + large * 1.3 + 4.0 + 16.0,
    );
    Some(
        iced::widget::responsive(move |size| {
            let (pw, ph) = (size.width, size.height);
            let dragging = state.scrub.pad_drag.filter(|d| d.press.slot == POV_SLOT);
            let place = dragging.map(|d| d.live).or(place);
            let scale = place.map_or(1.0, |p| p.scale);
            let (cw, ch) = (cw1 * scale, ch1 * scale);
            let (x, y) = match place {
                Some(p) => (p.x * pw, p.y * ph),
                None => (MARGIN, MARGIN),
            };
            let x = x.clamp(0.0, (pw - cw).max(0.0));
            let y = y.clamp(0.0, (ph - ch).max(0.0));
            let here = PadPlace {
                x: x / pw.max(1.0),
                y: y / ph.max(1.0),
                scale,
            };
            let press = |resize| {
                Message::PadPress(PadPress {
                    slot: POV_SLOT,
                    resize,
                    place: here,
                    pane: (pw, ph),
                    chip_w: cw1,
                    chip_h: ch1,
                })
            };
            let body = container(
                column![
                    first.widget(small * scale),
                    second.widget(large * scale),
                ]
                .spacing(4.0 * scale),
            )
            .padding([8.0 * scale, 12.0 * scale])
            .width(Length::Fixed(cw))
            .height(Length::Fixed(ch))
            .style(hud_chip_plate);
            let body = iced::widget::mouse_area(body)
                .on_press(press(false))
                .on_double_click(Message::PadReset(POV_SLOT))
                .interaction(if dragging.is_some() {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Grab
                });
            // As the input display's pads: an outline and a resize grip at
            // the bottom right, lit while hovered or dragged.
            let active = dragging.is_some() || state.scrub.pad_hover == Some(POV_SLOT);
            let outline = container(iced::widget::Space::new().width(Fill).height(Fill))
                .width(Fill)
                .height(Fill)
                .style(move |theme: &iced::Theme| iced::widget::container::Style {
                    border: iced::Border {
                        radius: 6.0.into(),
                        width: 1.5,
                        color: if active { theme.palette().primary } else { iced::Color::TRANSPARENT },
                    },
                    ..Default::default()
                });
            const GRIP: f32 = 14.0;
            let grip = container(
                iced::widget::mouse_area(container(iced::widget::Space::new().width(GRIP).height(GRIP)).style(
                    move |theme: &iced::Theme| iced::widget::container::Style {
                        background: active.then(|| theme.palette().primary.into()),
                        border: iced::Border {
                            radius: iced::border::Radius {
                                top_left: GRIP,
                                top_right: 0.0,
                                bottom_right: 6.0,
                                bottom_left: 0.0,
                            },
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ))
                .on_press(press(true))
                .interaction(iced::mouse::Interaction::ResizingDiagonallyDown),
            )
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom);
            let card = iced::widget::Stack::new()
                .width(Length::Fixed(cw))
                .height(Length::Fixed(ch))
                .push(body)
                .push(outline)
                .push(grip);
            let card = iced::widget::mouse_area(card)
                .on_enter(Message::PadHover(Some(POV_SLOT)))
                .on_exit(Message::PadHover(None));
            let mut layers = iced::widget::Stack::new()
                .width(Fill)
                .height(Fill)
                .push(iced::widget::pin(card).x(x).y(y));
            // On top: follows the cursor for a drag, and ends it on the
            // button going up anywhere in the pane (as the pads' own).
            let mut tracker = iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill))
                .on_move(Message::PadCursor);
            if let Some(d) = dragging {
                tracker = tracker.on_release(Message::PadRelease).interaction(if d.press.resize {
                    iced::mouse::Interaction::ResizingDiagonallyDown
                } else {
                    iced::mouse::Interaction::Grabbing
                });
            }
            layers = layers.push(tracker);
            layers.into()
        })
        .into(),
    )
}
