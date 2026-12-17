//! PvP telemetry: one always-visible, single-row bottom status bar. P1/P2 sit
//! beside five tiny inline sparklines (TPS, frame skew, local lead, rollback
//! depth, ping), each in an equal-width lane whose value sizes naturally. A
//! trailing frame-delay chip opens its slider in a small
//! popover, keeping the resting bar shallow. Split out of the session view so
//! the emulator/drawer layout in `mod.rs` isn't sharing a file with the
//! charting + tone math.

use super::super::*;
use super::{Message, PvpSession};
// Explicit so these win over iced's prelude `column!`/`row!` macros (see mod.rs).
use sweeten::widget::{column, row};

/// Live frame-delay control: a turtle-icon heading naming it, over the lobby's
/// frame-delay row (slider, fixed-width numeric readout, latency-driven
/// "suggest" wand). Lifting the title into the heading frees the control line so
/// the slider gets lobby-like width even in the compact panel. Frame delay is
/// purely local display lag, so dragging it mid-match takes effect on the next
/// rendered frame with no peer coordination.
fn frame_delay_control<'a>(lang: &'a LanguageIdentifier, pvp: &'a PvpSession) -> Element<'a, Message> {
    let fd = pvp.frame_delay();

    // Heading: turtle glyph + title, both muted — matches the metric-card
    // captions above so the control reads as part of the same panel.
    let heading = row![
        Icon::Turtle.widget().size(TEXT_BODY).style(widgets::muted_text_style),
        text(t!(lang, "settings-netplay-frame-delay"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Fill);

    // Slider fills the row; the value + wand take their natural sizes.
    let slider = iced::widget::slider(MIN_FRAME_DELAY..=MAX_FRAME_DELAY, fd, Message::SetFrameDelay)
        .style(widgets::chunky_slider)
        .width(Length::Fill);

    // "Suggest" button — the lobby's (`crate::session::suggest_frame_delay`),
    // off the median ping. Enabled whenever the link is live (`latency()` is
    // `Some`); before the first ping that reads `Some(ZERO)`, which just
    // suggests the lowest frame delay.
    let suggest_msg = pvp
        .latency()
        .map(|rtt| Message::SetFrameDelay(crate::session::suggest_frame_delay(Some(pvp.local_game()), rtt)));
    let suggest = widgets::icon_button_maybe(
        Icon::Wand,
        t!(lang, "lobby-frame-delay-suggest"),
        suggest_msg,
        crate::ui::style::STANDARD_PADDING,
    );

    let control = row![
        slider,
        text(format!("{}", fd)).size(TEXT_BODY).width(Length::Fixed(18.0)),
        suggest,
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Fill);

    column![heading, control]
        .spacing(3)
        .width(Length::Fixed(FRAME_DELAY_W))
        .into()
}

// Status-bar geometry. The five metric lanes divide the available width; each
// value takes its natural width and the sparkline flexes around it.
const FRAME_DELAY_W: f32 = 260.0;
const FRAME_DELAY_CLEARANCE: f32 = 52.0;
const SPARK_H: f32 = 16.0;
// Each metric's full-height value span (sample saturates into it). Chosen to
// line up with the tone thresholds so a point's height roughly tracks its color.
const TPS_SPAN: f32 = 8.0; // fps below target = floor of the chart
const SKEW_SPAN: i32 = 8; // ± about parity; 0 sits mid-height
const LEAD_SPAN: i32 = 24; // ± about zero; saturates well before the overflow bail
const DEPTH_SPAN: u32 = 8;
const PING_SPAN: u128 = 200;

/// A compact per-metric history chart for the persistent PvP panel. Each
/// retained sample is `(height fraction in 0..=1, tone)`, plotted left→right
/// (oldest→newest) as a thin line whose every segment and vertex is colored by
/// that sample's health tone — so the trend tells the same green/amber/red
/// story as the readout, point by point, instead of one flat color for the
/// whole line. `None` slots are gaps (e.g. skew/depth between rounds) and break
/// the line.
struct Sparkline {
    points: Vec<Option<(f32, StatTone)>>,
    /// Whether to wash the area below the trace (down to the chart floor) with a
    /// faint tint of each segment's tone. On for the one-sided metrics (tps,
    /// depth, ping); off for skew, which is bidirectional about its midline.
    fill_under: bool,
    /// Height fraction (0 = bottom, 1 = top) of a reference line to draw, or
    /// `None` for no line. Parity (mid-height) for skew, the value-0 floor for
    /// depth/ping — and `None` for tps, whose displayed floor is `target − 8`,
    /// not 0, so a "zero" line there would mislead.
    zero: Option<f32>,
}

impl Sparkline {
    fn view<'a>(self) -> Element<'a, Message> {
        // Fill the card's chart area; height is fixed so the row lays out cleanly.
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(SPARK_H))
            .into()
    }
}

/// The Debug tab's netgraph test, to find what the netgraph costs the
/// GPU: [`NETGRAPH_AS_SHIPPED`], [`NETGRAPH_NO_LINES`] (each graph's
/// panel only, no area or line; the numbers stay) or
/// [`NETGRAPH_CACHED`] (each graph redrawn about 15 times a second from
/// a cache). As shipped at every launch.
pub static NETGRAPH_TEST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(NETGRAPH_AS_SHIPPED);
pub const NETGRAPH_AS_SHIPPED: u8 = 0;
pub const NETGRAPH_NO_LINES: u8 = 1;
pub const NETGRAPH_CACHED: u8 = 2;

/// How often [`NETGRAPH_CACHED`] redraws a graph.
const CACHED_REDRAW: std::time::Duration = std::time::Duration::from_millis(66);

impl canvas::Program<Message> for Sparkline {
    /// For [`NETGRAPH_CACHED`]: the graph as last drawn, and when.
    type State = (canvas::Cache<Renderer>, std::cell::Cell<Option<std::time::Instant>>);

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        match NETGRAPH_TEST.load(std::sync::atomic::Ordering::Relaxed) {
            NETGRAPH_CACHED => {
                let (cache, drawn) = state;
                let now = std::time::Instant::now();
                if drawn.get().is_none_or(|at| now.duration_since(at) >= CACHED_REDRAW) {
                    cache.clear();
                    drawn.set(Some(now));
                }
                vec![cache.draw(renderer, bounds.size(), |frame| self.paint(frame, theme, bounds, false))]
            }
            test => {
                let mut frame = Frame::new(renderer, bounds.size());
                self.paint(&mut frame, theme, bounds, test == NETGRAPH_NO_LINES);
                vec![frame.into_geometry()]
            }
        }
    }
}

impl Sparkline {
    /// The graph into `frame`; with `panel_only`, just its background.
    fn paint(&self, frame: &mut Frame, theme: &Theme, bounds: Rectangle, panel_only: bool) {
        let palette = theme.extended_palette();
        let text_color = theme.palette().text;
        let n = self.points.len();
        let w = bounds.width;
        let h = bounds.height;
        // Inset vertically so points at the extremes (yf 0 or 1) keep the line
        // width fully on-canvas instead of clipping at the edge.
        const PAD: f32 = 2.0;
        let y_at = |yf: f32| PAD + (1.0 - yf.clamp(0.0, 1.0)) * (h - 2.0 * PAD);

        // Recessed background so the chart area reads as its own inset panel.
        let bg = Path::rounded_rectangle(Point::new(0.0, 0.0), bounds.size(), 3.0.into());
        frame.fill(
            &bg,
            Color {
                a: if palette.is_dark { 0.10 } else { 0.05 },
                ..text_color
            },
        );
        if panel_only {
            return;
        }

        // Fixed rolling window: samples sit a fixed pixel step apart with the
        // newest pinned to the right edge, so the trace scrolls in from the
        // right at full scale instead of stretching to fill while the buffer is
        // still filling up.
        let dx = w / (METRIC_HISTORY_LEN.saturating_sub(1).max(1) as f32);
        let x_at = |i: usize| w - (n.saturating_sub(1) - i) as f32 * dx;
        let point_at = |i: usize| self.points[i].map(|(yf, _)| Point::new(x_at(i), y_at(yf)));

        // A segment joins two adjacent samples and takes the newer one's
        // tone; a `None` sample breaks the line. Consecutive segments of one
        // tone form a run (first sample, last sample, tone), drawn as one
        // area and one line: a few paths per chart rather than two per
        // sample pair, each of which costs a tessellation on every redraw.
        let mut runs: Vec<(usize, usize, StatTone)> = Vec::new();
        for i in 0..n.saturating_sub(1) {
            if let (Some(_), Some((_, tone))) = (self.points[i], self.points[i + 1]) {
                match runs.last_mut() {
                    Some((_, last, run_tone)) if *last == i && *run_tone == tone => *last = i + 1,
                    _ => runs.push((i, i + 1, tone)),
                }
            }
        }
        // Every sample inside a run has a reading.
        let run_points = |first: usize, last: usize| (first..=last).filter_map(point_at);

        // Tone wash below the trace, down to the chart floor, per run.
        if self.fill_under {
            let base = y_at(0.0);
            for &(first, last, tone) in &runs {
                let area = Path::new(|p| {
                    p.move_to(Point::new(x_at(first), base));
                    for pt in run_points(first, last) {
                        p.line_to(pt);
                    }
                    p.line_to(Point::new(x_at(last), base));
                    p.close();
                });
                frame.fill(
                    &area,
                    Color {
                        a: 0.3,
                        ..stat_tone_color(theme, tone)
                    },
                );
            }
        }

        // Reference line where one is meaningful (parity for skew, the value-0
        // floor for depth/ping). Drawn over the fill so it stays visible, under
        // the trace.
        if let Some(z) = self.zero {
            let zero_y = y_at(z);
            frame.stroke(
                &Path::line(Point::new(0.0, zero_y), Point::new(w, zero_y)),
                Stroke::default()
                    .with_color(Color { a: 0.22, ..text_color })
                    .with_width(1.0),
            );
        }

        // The trace itself: a hairline per run, in the run's tone. Round
        // joins and caps give the same outline as separate round-capped
        // segments. No vertices/dots: the connected segments are the whole chart.
        for &(first, last, tone) in &runs {
            let trace = Path::new(|p| {
                let mut pts = run_points(first, last);
                if let Some(start) = pts.next() {
                    p.move_to(start);
                }
                for pt in pts {
                    p.line_to(pt);
                }
            });
            frame.stroke(
                &trace,
                Stroke::default()
                    .with_color(stat_tone_color(theme, tone))
                    .with_width(1.0)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        }
    }
}

/// One telemetry lane in the compact bar: icon, tiny sparkline, naturally sized
/// current value. The full localized caption moves to a tooltip, preserving the
/// meaning without adding a second line to the bar.
/// A lane's three parts, laid straight into the bar's row (not a row of
/// their own): every chart is then an equal share of the room the
/// icons and readouts leave, whatever their readouts' widths.
fn telemetry_card<'a>(
    icon: Icon,
    caption: String,
    control: Element<'a, Message>,
    value: Element<'a, Message>,
) -> [Element<'a, Message>; 3] {
    let icon = iced::widget::tooltip(
        icon.widget().size(14.0).style(widgets::muted_text_style),
        widgets::tooltip_bubble(caption),
        iced::widget::tooltip::Position::Top,
    )
    .gap(5);
    [icon.into(), control, value]
}

/// A right-aligned monospace value readout, tinted by `tone`.
fn value_text<'a>(s: String, tone: Option<StatTone>) -> Element<'a, Message> {
    text(s)
        .size(TEXT_CAPTION)
        .font(iced::Font::MONOSPACE)
        .style(move |theme: &iced::Theme| iced::widget::text::Style {
            color: Some(tone.map_or_else(|| theme.palette().text, |t| stat_tone_color(theme, t))),
        })
        .into()
}

/// TPS readout: current rate over its live cap, compressed to fit a status lane.
fn tps_value<'a>(tps: f32, fps_target: f32, tone: StatTone) -> Element<'a, Message> {
    row![
        text(format!("{:5.2}", tps))
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE)
            .style(move |theme: &iced::Theme| iced::widget::text::Style {
                color: Some(stat_tone_color(theme, tone)),
            }),
        text(format!("/{:5.2}", fps_target))
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE)
            .style(widgets::muted_text_style),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

/// One metric card: build its sparkline series by mapping every retained sample
/// through `point` (returning `None` for slots with no reading, which become
/// gaps), and read the current value off the newest sample via `value` (showing
/// `—` muted when there's nothing yet, e.g. skew/depth between rounds).
fn metric_card<'a>(
    icon: Icon,
    caption: String,
    fill_under: bool,
    zero: Option<f32>,
    history: &std::collections::VecDeque<MetricSample>,
    point: impl Fn(&MetricSample) -> Option<(f32, StatTone)>,
    value: impl Fn(&MetricSample) -> Option<Element<'a, Message>>,
) -> [Element<'a, Message>; 3] {
    let points = history.iter().map(&point).collect();
    let value = history
        .back()
        .and_then(value)
        .unwrap_or_else(|| value_text("—".to_string(), Some(StatTone::Muted)));
    telemetry_card(
        icon,
        caption,
        Sparkline {
            points,
            fill_under,
            zero,
        }
        .view(),
        value,
    )
}

/// The five compact metric lanes. Each chart reads its rolling window from
/// `history` and its current value from the newest sample.
fn telemetry_content<'a>(
    lang: &'a LanguageIdentifier,
    history: &std::collections::VecDeque<MetricSample>,
    spectate: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    // `zero` is the reference line: parity (mid-height) for skew, the value-0
    // floor for depth/ping, and `None` for tps (its floor is `target − 8`, so a
    // "zero" line there would mislead).
    let tps_card = metric_card(
        Icon::Gauge,
        t!(lang, "session-stat-tps"),
        true,
        None,
        history,
        |s| {
            (s.fps_target > 0.0).then(|| {
                let yf = (s.tps - (s.fps_target - TPS_SPAN)) / TPS_SPAN;
                (yf.clamp(0.0, 1.0), tone_for_tps(s.tps, s.fps_target))
            })
        },
        |s| (s.fps_target > 0.0).then(|| tps_value(s.tps, s.fps_target, tone_for_tps(s.tps, s.fps_target))),
    );

    let skew_card = metric_card(
        Icon::ArrowLeftRight,
        t!(lang, "session-stat-skew"),
        false,
        Some(0.5),
        history,
        |s| {
            s.round.map(|(skew, _, _)| {
                let yf = (skew.clamp(-SKEW_SPAN, SKEW_SPAN) as f32 + SKEW_SPAN as f32) / (2.0 * SKEW_SPAN as f32);
                (yf, tone_for_skew(skew))
            })
        },
        |s| {
            s.round
                .map(|(skew, _, _)| value_text(fmt_skew(skew), Some(tone_for_skew(skew))))
        },
    );

    let lead_card = metric_card(
        Icon::SportShoe,
        t!(lang, "session-stat-lead"),
        false,
        Some(0.5),
        history,
        |s| {
            s.round.map(|(_, _, lead)| {
                let yf = (lead.clamp(-LEAD_SPAN, LEAD_SPAN) as f32 + LEAD_SPAN as f32) / (2.0 * LEAD_SPAN as f32);
                (yf, tone_for_lead(lead))
            })
        },
        |s| {
            s.round
                .map(|(_, _, lead)| value_text(fmt_lead(lead), Some(tone_for_lead(lead))))
        },
    );

    let depth_card = metric_card(
        Icon::GitMergeConflict,
        t!(lang, "session-stat-depth"),
        true,
        Some(0.0),
        history,
        |s| {
            s.round
                .map(|(_, depth, _)| (depth.min(DEPTH_SPAN) as f32 / DEPTH_SPAN as f32, tone_for_depth(depth)))
        },
        |s| {
            s.round
                .map(|(_, depth, _)| value_text(fmt_depth(depth), Some(tone_for_depth(depth))))
        },
    );

    let ping_card = metric_card(
        Icon::ChevronsLeftRightEllipsis,
        t!(lang, "session-stat-ping"),
        true,
        Some(0.0),
        history,
        |s| {
            s.ping_ms
                .map(|ping_ms| (ping_ms.min(PING_SPAN) as f32 / PING_SPAN as f32, tone_for_ping(ping_ms)))
        },
        |s| {
            s.ping_ms
                .map(|ping_ms| value_text(fmt_ping(ping_ms), Some(tone_for_ping(ping_ms))))
        },
    );

    // One row of every lane's parts, 5 apart, the dividers 8 from them.
    let divider = || container(status_divider()).padding([0, 3]);
    let mut lanes = row![].spacing(5).align_y(Alignment::Center).width(Fill);
    for (i, card) in [tps_card, skew_card, lead_card, depth_card, ping_card].into_iter().enumerate() {
        if i > 0 {
            lanes = lanes.push(divider());
        }
        for part in card {
            lanes = lanes.push(part);
        }
    }
    lanes
        .push_maybe(spectate.is_some().then(divider))
        .push_maybe(spectate)
        .into()
}

/// Semantic tone for a PvP telemetry value. The icon always rides
/// muted; only the value picks up `Good`/`Warn`/`Bad` so color reads
/// as "this number means something is healthy / borderline / wrong"
/// rather than mere decoration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StatTone {
    Muted,
    Good,
    Warn,
    Bad,
}

fn stat_tone_color(theme: &iced::Theme, tone: StatTone) -> iced::Color {
    match tone {
        StatTone::Muted => widgets::muted_color(theme),
        StatTone::Good => theme.extended_palette().success.strong.color,
        // Amber lives outside iced's default palette, so hardcode a
        // tone that reads on both the dark navy and light parchment
        // HUD plates.
        StatTone::Warn => iced::Color::from_rgb(0.92, 0.67, 0.18),
        StatTone::Bad => theme.extended_palette().danger.strong.color,
    }
}

// Health tone per metric. Shared by the current readout and sparkline so the
// number and chart points always agree
// on green/amber/red.

/// TPS vs the live fps target: green at/near rate, amber as it dips, red when
/// it falls well behind (visible netplay stutter). Muted before a target exists.
fn tone_for_tps(tps: f32, fps_target: f32) -> StatTone {
    if fps_target <= 0.0 {
        StatTone::Muted
    } else if tps >= fps_target - 1.0 {
        StatTone::Good
    } else if tps >= fps_target - 5.0 {
        StatTone::Warn
    } else {
        StatTone::Bad
    }
}

/// Clock skew: green near parity, amber drifting, red far out, by `|skew|`.
fn tone_for_skew(skew: i32) -> StatTone {
    match skew.unsigned_abs() {
        0..=3 => StatTone::Good,
        4..=7 => StatTone::Warn,
        _ => StatTone::Bad,
    }
}

/// Local lead by `|lead|`: green at a healthy steady lead, amber as it climbs,
/// red when it runs far from zero in either direction (the remote is lagging and
/// we're heading toward the bail, or we've fallen behind it).
fn tone_for_lead(lead: i32) -> StatTone {
    match lead.unsigned_abs() {
        0..=8 => StatTone::Good,
        9..=16 => StatTone::Warn,
        _ => StatTone::Bad,
    }
}

/// Rollback depth: green shallow, amber climbing, red when speculation runs deep.
fn tone_for_depth(depth: u32) -> StatTone {
    match depth {
        0..=2 => StatTone::Good,
        3..=5 => StatTone::Warn,
        _ => StatTone::Bad,
    }
}

/// Latency band: green under 80 ms, amber under 140 ms, red beyond.
fn tone_for_ping(ping_ms: u128) -> StatTone {
    if ping_ms < 80 {
        StatTone::Good
    } else if ping_ms < 140 {
        StatTone::Warn
    } else {
        StatTone::Bad
    }
}

// Value formatting for the telemetry readouts.

/// Signed skew in a 3-wide field; bare `0` at parity reads calmer than `+0`.
fn fmt_skew(skew: i32) -> String {
    if skew == 0 {
        "  0".to_string()
    } else {
        format!("{skew:+3}")
    }
}
/// Signed local lead in ticks; bare `0` at zero reads calmer than `+0`.
fn fmt_lead(lead: i32) -> String {
    if lead == 0 {
        "  0".to_string()
    } else {
        format!("{lead:+3}")
    }
}
/// Rollback depth.
fn fmt_depth(depth: u32) -> String {
    format!("{depth:3}")
}
/// Latency in ms.
fn fmt_ping(ping_ms: u128) -> String {
    format!("{ping_ms:3} ms")
}

/// Persistent player legend. Each arrow marks that player's battlefield position.
fn players_header<'a>(lang: &'a LanguageIdentifier, pvp: &'a PvpSession) -> Element<'a, Message> {
    let side = |arrow: Icon, seat: &'static str, name: String, color_index: Option<u8>| -> Element<'a, Message> {
        // Never wrapped: the lanes beside give way (their charts shrink)
        // rather than the legend folding onto two lines.
        row![
            player_arrow(arrow, color_index),
            text(seat)
                .size(TEXT_CAPTION)
                .font(iced::Font::MONOSPACE)
                .wrapping(iced::advanced::text::Wrapping::None),
            text(name)
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style)
                .wrapping(iced::advanced::text::Wrapping::None),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
    };

    let (local_seat, remote_seat) = if pvp.local_player_index() == 0 {
        ("P1", "P2")
    } else {
        ("P2", "P1")
    };
    let [local_color, remote_color] = pvp.firmware_colors();
    let (you, opponent) = (t!(lang, "play-you"), t!(lang, "play-opponent"));
    row![
        side(Icon::ArrowDown, local_seat, you, local_color),
        side(Icon::ArrowUp, remote_seat, opponent, remote_color),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// Hairline between the player legend, telemetry lanes, and frame-delay chip.
fn status_divider<'a>() -> Element<'a, Message> {
    container(
        iced::widget::Space::new()
            .width(Length::Fixed(1.0))
            .height(Length::Fixed(20.0)),
    )
    .style(|theme: &iced::Theme| iced::widget::container::Style {
        background: Some(iced::Background::Color(Color {
            a: 0.14,
            ..theme.palette().text
        })),
        ..Default::default()
    })
    .into()
}

/// Spectators, on the side that uploads the match: the netgraph's last
/// lane, an eye (muted, as the lanes' icons) and the spectator count in
/// the lanes' number font while it is up, or a word for what it is
/// doing otherwise. Its own width; the graph lanes give way to it.
fn spectate_chip<'a>(lang: &'a LanguageIdentifier, status: &sango_spectate::Status) -> Element<'a, Message> {
    use sango_spectate::State;
    let (label, tip, tone) = match status.state() {
        State::Connecting => (
            t!(lang, "session-spectate-connecting"),
            t!(lang, "session-spectate-connecting-tip"),
            StatTone::Muted,
        ),
        State::Streaming => {
            // Who is watching, under the count (anonymous ones aren't named).
            let names = status.viewer_names();
            let mut tip = t!(lang, "session-spectate-streaming-tip", viewers = status.viewers());
            if !names.is_empty() {
                tip = format!("{tip}\n{}", names.join("\n"));
            }
            (status.viewers().to_string(), tip, StatTone::Good)
        }
        State::Reconnecting => (
            t!(lang, "session-spectate-reconnecting"),
            t!(lang, "session-spectate-reconnecting-tip"),
            StatTone::Warn,
        ),
        State::Ended => (
            t!(lang, "session-spectate-ended"),
            t!(lang, "session-spectate-ended-tip"),
            StatTone::Muted,
        ),
        State::Stopped => (
            t!(lang, "session-spectate-stopped"),
            status
                .error()
                .map(|e| t!(lang, "session-spectate-stopped-tip-error", error = e))
                .unwrap_or_else(|| t!(lang, "session-spectate-stopped-tip")),
            StatTone::Bad,
        ),
    };
    let icon = iced::widget::tooltip(
        Icon::Eye.widget().size(14.0).style(widgets::muted_text_style),
        widgets::tooltip_bubble(tip),
        iced::widget::tooltip::Position::Top,
    )
    .gap(5);
    row![icon, value_text(label, Some(tone))]
        .spacing(5)
        .align_y(Alignment::Center)
        .into()
}

/// Resting frame-delay control: current value and disclosure chevron only. The
/// full slider is intentionally out of the bar until requested.
fn frame_delay_chip<'a>(lang: &'a LanguageIdentifier, pvp: &'a PvpSession, open: bool) -> Element<'a, Message> {
    let chip = button(
        row![
            Icon::Turtle.widget().size(14.0),
            text(pvp.frame_delay().to_string())
                .size(TEXT_CAPTION)
                .font(iced::Font::MONOSPACE)
                .width(Length::Fixed(14.0)),
            if open { Icon::ChevronDown } else { Icon::ChevronUp }
                .widget()
                .size(11.0)
                .style(widgets::muted_text_style),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([3.0, 6.0])
    .style(widgets::neutral)
    .on_press(Message::ToggleFrameDelayControl);
    iced::widget::tooltip(
        chip,
        widgets::tooltip_bubble(t!(lang, "settings-netplay-frame-delay")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(5)
    .into()
}

/// PvP netgraph. P1/P2 and all five tiny charts occupy one
/// stable row; the trailing chip is the only disclosure control.
pub(super) fn telemetry_panel<'a>(
    lang: &'a LanguageIdentifier,
    pvp: &'a PvpSession,
    state: &'a State,
    net_sim: bool,
) -> Element<'a, Message> {
    let spectate = state
        .pvp_panes
        .as_ref()
        .and_then(|p| p.spectate.as_ref())
        .and_then(|s| s.status.as_deref())
        .map(|s| spectate_chip(lang, s));
    // The legend, a divider and the lanes, spaced and centred as the
    // row around them (unspaced and top-aligned, the legend sat high
    // against the divider).
    let bar = row![container(players_header(lang, pvp)).width(Length::Shrink)]
        .push(status_divider())
        .push(telemetry_content(lang, &state.metric_history, spectate))
        .spacing(8)
        .align_y(Alignment::Center);
    // Spaced as the row inside it: the tester chip's commit moved the
    // spacing onto a wrapper, and the divider sat flush against the
    // spectator count and the frame delay chip.
    let bar = row![bar, status_divider()]
        .push_maybe(net_sim.then(|| net_sim_chip(lang, state.net_sim_control.shown())))
        .push(frame_delay_chip(lang, pvp, state.frame_delay_control.shown()))
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Fill);
    let panel = container(bar).padding([6.0, 8.0]).width(Fill).style(hud_chip_plate);

    // Around the pane, the game's black backdrop, not the page's gray.
    let bar = container(panel)
        .width(Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 12.0,
            bottom: 8.0,
            left: 12.0,
        })
        .style(|_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(iced::Color::BLACK)),
            ..Default::default()
        });
    // Its height goes to the game region (see `view`).
    iced::widget::sensor(bar)
        .on_show(|size| Message::TelemetryResized(size.height))
        .on_resize(|size| Message::TelemetryResized(size.height))
        .into()
}

/// Small frame-delay popover anchored immediately above the persistent bar.
/// It is the only collapsible piece of telemetry; opening it never changes the
/// bar's size or the game-region layout.
pub(super) fn frame_delay_overlay<'a>(
    lang: &'a LanguageIdentifier,
    pvp: &'a PvpSession,
    state: &'a State,
) -> Option<Element<'a, Message>> {
    let now = iced::time::Instant::now();
    if !state.frame_delay_control.visible(now) {
        return None;
    }
    let popup = container(frame_delay_control(lang, pvp))
        .padding(12)
        .style(widgets::panel);
    Some(
        container(anim::pop(popup, state.frame_delay_control.progress(now), 8.0))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: FRAME_DELAY_CLEARANCE,
                left: 0.0,
            })
            .into(),
    )
}

// ---------------------------------------------------------------------------
// Network conditions tester (Debug tab): a chip beside the frame-delay one
// and its flyout, which edit `sango_net::netsim`'s simulated conditions.

const NET_SIM_W: f32 = 460.0;
const NET_SIM_LABEL_W: f32 = 104.0;
const NET_SIM_VALUE_W: f32 = 52.0;

/// One row of per-direction sliders: its label key, unit, range, and how it
/// reads and writes a [`sango_net::netsim::Direction`].
struct NetSimRow {
    key: &'static str,
    unit: &'static str,
    range: std::ops::RangeInclusive<u32>,
    get: fn(&sango_net::netsim::Direction) -> u32,
    set: fn(&mut sango_net::netsim::Direction, u32),
}

fn net_sim_rows() -> [NetSimRow; 5] {
    [
        NetSimRow {
            key: "net-sim-delay",
            unit: "ms",
            range: 0..=500,
            get: |d| d.delay_ms,
            set: |d, v| d.delay_ms = v,
        },
        NetSimRow {
            key: "net-sim-jitter",
            unit: "ms",
            range: 0..=200,
            get: |d| d.jitter_ms,
            set: |d, v| d.jitter_ms = v,
        },
        NetSimRow {
            key: "net-sim-loss",
            unit: "%",
            range: 0..=50,
            get: |d| d.loss_pct as u32,
            set: |d, v| d.loss_pct = v as u8,
        },
        NetSimRow {
            key: "net-sim-burst",
            unit: "",
            range: 1..=10,
            get: |d| d.burst.max(1) as u32,
            set: |d, v| d.burst = v as u8,
        },
        NetSimRow {
            key: "net-sim-dup",
            unit: "%",
            range: 0..=20,
            get: |d| d.dup_pct as u32,
            set: |d, v| d.dup_pct = v as u8,
        },
    ]
}

/// A slider with its value and unit after it.
fn net_sim_slider<'a>(
    range: std::ops::RangeInclusive<u32>,
    v: u32,
    value: String,
    on_change: impl Fn(u32) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        iced::widget::slider(range, v, on_change)
            .style(widgets::chunky_slider)
            .width(Fill),
        text(value)
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE)
            .width(Length::Fixed(NET_SIM_VALUE_W)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Fill)
    .into()
}

fn net_sim_label<'a>(s: String) -> Element<'a, Message> {
    text(s)
        .size(TEXT_CAPTION)
        .style(widgets::muted_text_style)
        .width(Length::Fixed(NET_SIM_LABEL_W))
        .into()
}

/// A row of small buttons, one per duration, each sending `msg(ms)`.
fn net_sim_shots<'a>(label: String, shots: &[u32], msg: fn(u32) -> Message) -> Element<'a, Message> {
    let mut r = row![net_sim_label(label)].spacing(6).align_y(Alignment::Center);
    for &ms in shots {
        let s = if ms < 100 {
            format!("{ms} ms")
        } else if ms % 1000 == 0 {
            format!("{} s", ms / 1000)
        } else {
            format!("{} s", ms as f32 / 1000.0)
        };
        r = r.push(
            button(text(s).size(TEXT_CAPTION))
                .padding([3.0, 8.0])
                .style(widgets::neutral)
                .on_press(msg(ms)),
        );
    }
    r.into()
}

/// The flyout's body: the per-direction sliders, lag spikes, one-off cut
/// off / freeze buttons, and what was done to the datagrams so far.
fn net_sim_control<'a>(lang: &'a LanguageIdentifier, linked: bool) -> Element<'a, Message> {
    use sango_net::netsim::{self, Conditions};
    let c = netsim::conditions();

    let heading = row![
        Icon::FlaskConical.widget().size(TEXT_BODY).style(widgets::muted_text_style),
        text(t!(lang, "net-sim-title"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style)
            .width(Fill),
        iced::widget::checkbox(linked)
            .label(t!(lang, "net-sim-linked"))
            .text_size(TEXT_CAPTION)
            .size(14)
            .on_toggle(Message::NetSimLinked),
        button(text(t!(lang, "net-sim-reset")).size(TEXT_CAPTION))
            .padding([3.0, 8.0])
            .style(widgets::neutral)
            .on_press(Message::NetSimReset),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Fill);

    // Column headers: one column when both ways move together.
    let mut header = row![net_sim_label(String::new())].spacing(12);
    if linked {
        header = header.push(net_sim_label(t!(lang, "net-sim-both")).into_width_fill());
    } else {
        header = header
            .push(net_sim_label(t!(lang, "net-sim-outgoing")).into_width_fill())
            .push(net_sim_label(t!(lang, "net-sim-incoming")).into_width_fill());
    }

    let mut grid = column![header].spacing(6);
    for r in net_sim_rows() {
        let mut line = row![net_sim_label(crate::i18n::t(lang, r.key))]
            .spacing(12)
            .align_y(Alignment::Center);
        let ways: &[bool] = if linked { &[true] } else { &[true, false] };
        for &outgoing in ways {
            let d = if outgoing { c.outgoing } else { c.incoming };
            let v = (r.get)(&d);
            let set = r.set;
            let value = if r.unit.is_empty() {
                format!("{v}")
            } else {
                format!("{v} {}", r.unit)
            };
            line = line.push(net_sim_slider(r.range.clone(), v, value, move |v| {
                let mut c: Conditions = netsim::conditions();
                if outgoing {
                    set(&mut c.outgoing, v);
                } else {
                    set(&mut c.incoming, v);
                }
                if linked {
                    c.incoming = c.outgoing;
                }
                Message::SetNetSim(c)
            }));
        }
        grid = grid.push(line);
    }

    let spikes = row![
        net_sim_label(t!(lang, "net-sim-spikes")),
        net_sim_slider(
            0..=30,
            c.spike_every_s,
            if c.spike_every_s == 0 {
                t!(lang, "net-sim-off")
            } else {
                format!("{} s", c.spike_every_s)
            },
            |v| {
                let mut c = sango_net::netsim::conditions();
                c.spike_every_s = v;
                if v > 0 && c.spike_ms == 0 {
                    c.spike_ms = 300;
                }
                Message::SetNetSim(c)
            },
        ),
        net_sim_slider(0..=2000, c.spike_ms, format!("{} ms", c.spike_ms), |v| {
            let mut c = sango_net::netsim::conditions();
            c.spike_ms = v / 50 * 50;
            Message::SetNetSim(c)
        }),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let spike_note = row![
        net_sim_label(String::new()),
        text(t!(lang, "net-sim-spikes-tip"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(12);

    let cut = net_sim_shots(t!(lang, "net-sim-cut"), &[500, 1500, 5000, 15000], Message::NetSimDropFor);
    let freeze = net_sim_shots(t!(lang, "net-sim-freeze"), &[250, 500, 1000, 3000], Message::NetSimHoldFor);

    // A slow PC rather than the network: rollbacks that take longer
    // than this PC's, and one-off late frames.
    let slow = row![
        net_sim_label(t!(lang, "net-sim-slow-rollbacks")),
        net_sim_slider(
            0..=50,
            c.slow_rollback_ms,
            if c.slow_rollback_ms == 0 {
                t!(lang, "net-sim-off")
            } else {
                format!("+{} ms", c.slow_rollback_ms)
            },
            |v| {
                let mut c = sango_net::netsim::conditions();
                c.slow_rollback_ms = v;
                Message::SetNetSim(c)
            },
        ),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let late = net_sim_shots(t!(lang, "net-sim-late-frame"), &[20, 50, 100, 250], Message::NetSimLateFrame);
    let slow_note = row![
        net_sim_label(String::new()),
        text(t!(lang, "net-sim-slow-tip"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(12);

    // What has been done so far, and a one-off still running.
    let (out, inc) = netsim::counts();
    let counts = |c: netsim::Counts| {
        t!(
            lang,
            "net-sim-counts",
            lost = c.dropped as i64,
            late = c.delayed as i64,
            twice = c.duplicated as i64,
            seen = c.seen as i64
        )
    };
    let mut status = column![
        text(format!("{}: {}", t!(lang, "net-sim-outgoing"), counts(out)))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        text(format!("{}: {}", t!(lang, "net-sim-incoming"), counts(inc)))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(2);
    let (dropping, holding) = netsim::pending();
    let secs = |d: std::time::Duration| format!("{:.1}", d.as_secs_f32());
    if let Some(d) = dropping {
        status = status.push(value_text(t!(lang, "net-sim-cutting", s = secs(d)), Some(StatTone::Bad)));
    }
    if let Some(d) = holding {
        status = status.push(value_text(t!(lang, "net-sim-freezing", s = secs(d)), Some(StatTone::Warn)));
    }

    column![
        heading,
        grid,
        spikes,
        spike_note,
        cut,
        freeze,
        slow,
        late,
        slow_note,
        text(t!(lang, "net-sim-tip"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        status,
    ]
    .spacing(10)
    .width(Length::Fixed(NET_SIM_W))
    .into()
}

trait IntoWidthFill<'a> {
    fn into_width_fill(self) -> Element<'a, Message>;
}

impl<'a> IntoWidthFill<'a> for Element<'a, Message> {
    fn into_width_fill(self) -> Element<'a, Message> {
        container(self).width(Fill).into()
    }
}

/// Resting tester chip: a flask, amber while anything is simulated.
fn net_sim_chip<'a>(lang: &'a LanguageIdentifier, open: bool) -> Element<'a, Message> {
    let active = sango_net::netsim::active();
    let flask = Icon::FlaskConical.widget().size(14.0).style(move |theme: &iced::Theme| {
        iced::widget::text::Style {
            color: active.then(|| stat_tone_color(theme, StatTone::Warn)),
        }
    });
    let chip = button(
        row![
            flask,
            if open { Icon::ChevronDown } else { Icon::ChevronUp }
                .widget()
                .size(11.0)
                .style(widgets::muted_text_style),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([3.0, 6.0])
    .style(widgets::neutral)
    .on_press(Message::ToggleNetSimControl);
    let tip = if active {
        t!(lang, "net-sim-active-tip")
    } else {
        t!(lang, "net-sim-title")
    };
    iced::widget::tooltip(chip, widgets::tooltip_bubble(tip), iced::widget::tooltip::Position::Top)
        .gap(5)
        .into()
}

/// The tester's flyout, anchored above the bar like the frame-delay one.
pub(super) fn net_sim_overlay<'a>(lang: &'a LanguageIdentifier, state: &'a State) -> Option<Element<'a, Message>> {
    let now = iced::time::Instant::now();
    if !state.net_sim_control.visible(now) {
        return None;
    }
    // Presses on the plate stay on it.
    let popup = iced::widget::mouse_area(
        container(net_sim_control(lang, state.net_sim_linked))
            .padding(12)
            .style(widgets::panel),
    )
    .on_press(Message::Nothing);
    Some(
        container(anim::pop(popup, state.net_sim_control.progress(now), 8.0))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: FRAME_DELAY_CLEARANCE,
                left: 0.0,
            })
            .into(),
    )
}
