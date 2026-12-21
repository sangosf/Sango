//! The HUD chrome: the top bar and its scanlines, the cyberworld
//! backdrop and Brother Band chain, framed panels and modals, and the VS
//! matchup splitter.

use super::*;
// Explicit: a macro reached only through the glob above is ambiguous.
use sweeten::widget::row;

/// Top nav strip background. Vertical gradient (lighter top, darker
/// bottom) so it reads as a console plate catching overhead light
/// rather than a flat sheet of pixels. Drops a soft shadow onto
/// the body surface below so the seam between HUD and content
/// feels lifted, not stamped. The accent scanline is rendered as
/// a separate row underneath; this style intentionally has no
/// bottom border so the two layers don't fight.
pub fn hud_bar(theme: &Theme) -> iced::widget::container::Style {
    let p = theme.extended_palette();
    let bg = theme.palette().background;
    let text = theme.palette().text;
    let (top, bottom) = if p.is_dark {
        // Pull toward black at the bottom; the top stays close to
        // the bg color so the gradient is felt, not seen. Uniform
        // channel decay — the old blue-retaining multipliers were
        // a navy-era trick that re-tints a neutral base cool.
        (
            iced::Color {
                r: bg.r * 0.7,
                g: bg.g * 0.7,
                b: bg.b * 0.7,
                a: 1.0,
            },
            iced::Color {
                r: bg.r * 0.4,
                g: bg.g * 0.4,
                b: bg.b * 0.4,
                a: 1.0,
            },
        )
    } else {
        // Light theme: subtle parchment gradient — top slightly
        // tinted toward text, bottom slightly more so.
        (mix(bg, text, 0.05), mix(bg, text, 0.12))
    };
    iced::widget::container::Style {
        background: Some(iced::Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(0.0)
                .add_stop(0.0, top)
                .add_stop(1.0, bottom),
        ))),
        text_color: Some(text),
        shadow: iced::Shadow {
            color: iced::Color {
                a: if p.is_dark { 0.45 } else { 0.18 },
                ..iced::Color::BLACK
            },
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

/// Body surface (everything below the HUD bar). Paints no
/// background of its own — the content layer rides on
/// [`cyber_backdrop`], stacked underneath by `App::view`, and an
/// opaque fill here would blot the cyberworld out.
pub fn body_surface(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: None,
        text_color: Some(theme.palette().text),
        ..Default::default()
    }
}

/// The cyberworld backdrop — the Legacy Collection's PET menu
/// background, drawn instead of shipped as a bitmap: a vertical
/// wash that falls toward black, five star
/// patterns from the SF1 bosses' constellations (a fresh pick each
/// launch, see [`super::constellations::picks`]), two short
/// heartbeat traces in from the edges and a few twinkle stars. Static — no
/// animation — and cached; the geometry only re-tessellates when
/// the canvas resizes, the theme flips or the pick is rerolled.
/// One constellation as the backdrop draws it: stick-figure lines
/// with a dot per star, sized by magnitude, the brightest haloed.
/// Centered on `at`, longer side `s` across; `color`'s alpha scales
/// every layer (the backdrop's light-theme dimming and slot boost).
fn draw_constellation(
    frame: &mut iced::widget::canvas::Frame,
    c: &super::constellations::Constellation,
    at: iced::Point,
    s: f32,
    color: iced::Color,
) {
    use iced::widget::canvas::{Path, Stroke, Style};
    let g = |a: f32| iced::Color { a: a * color.a, ..color };
    let pts: Vec<(iced::Point, f32)> = super::constellations::projected(c)
        .into_iter()
        .map(|(x, y, mag)| (iced::Point::new(at.x + x * s, at.y + y * s), mag))
        .collect();
    let lines = Path::new(|b| {
        for &(a, z) in c.lines {
            b.move_to(pts[a as usize].0);
            b.line_to(pts[z as usize].0);
        }
    });
    frame.stroke(
        &lines,
        Stroke {
            style: Style::Solid(g(0.16)),
            width: 1.2,
            ..Stroke::default()
        },
    );
    for &(p, mag) in &pts {
        let r = (3.4 - 0.5 * mag).clamp(1.2, 3.4);
        if mag < 2.2 {
            frame.fill(&Path::circle(p, r * 4.0), g(0.04));
            frame.stroke(
                &Path::circle(p, r * 2.4),
                Stroke {
                    style: Style::Solid(g(0.12)),
                    width: 1.0,
                    ..Stroke::default()
                },
            );
        }
        frame.fill(&Path::circle(p, r), g(0.45));
    }
}

/// A single constellation from [`super::constellations::ALL`] drawn
/// the way the backdrop draws it, filling its own box (Debug tab
/// gallery). `boost` multiplies the alpha, to look at it brighter.
pub fn constellation_preview<'a, M: 'a>(index: usize, boost: f32) -> Element<'a, M> {
    use iced::widget::canvas::{self, Canvas};
    struct Preview(usize, f32);
    impl<M> canvas::Program<M> for Preview {
        type State = ();
        fn draw(
            &self,
            _state: &(),
            renderer: &iced::Renderer,
            theme: &Theme,
            bounds: iced::Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<canvas::Geometry> {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            let lvl = if theme.extended_palette().is_dark { 1.0 } else { 0.40 };
            let c = &super::constellations::ALL[self.0];
            let s = bounds.width.min(bounds.height) * 0.8;
            let at = iced::Point::new(bounds.width / 2.0, bounds.height / 2.0);
            draw_constellation(
                &mut frame,
                c,
                at,
                s,
                iced::Color { a: (lvl * self.1).min(2.2), ..theme.palette().primary },
            );
            vec![frame.into_geometry()]
        }
    }
    Canvas::new(Preview(index, boost)).width(Length::Fill).height(Length::Fill).into()
}

pub fn cyber_backdrop<'a, M: 'a>() -> Element<'a, M> {
    use iced::widget::canvas::{self, gradient, Canvas, Path, Stroke, Style};
    use iced::{Point, Rectangle, Renderer};

    struct Backdrop;

    #[derive(Default)]
    struct State {
        cache: canvas::Cache,
        /// Palette fingerprint the cached geometry was drawn with.
        /// `Cache` only invalidates on size changes, so theme flips
        /// have to clear it by hand or the old colors stick. Covers
        /// both the background AND the primary — an accent change
        /// keeps the background identical, and the whole point of
        /// the backdrop is the accent-colored glow.
        key: std::cell::Cell<u64>,
    }

    impl<M> canvas::Program<M> for Backdrop {
        type State = State;

        fn draw(
            &self,
            state: &State,
            renderer: &Renderer,
            theme: &Theme,
            bounds: Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<canvas::Geometry> {
            let bg = theme.palette().background;
            let primary = theme.palette().primary;
            let dark = theme.extended_palette().is_dark;
            let fp = |c: iced::Color| {
                (((c.r * 255.0) as u64) << 16) | (((c.g * 255.0) as u64) << 8) | ((c.b * 255.0) as u64)
            };
            // The constellation pick's seed too, so a Debug-tab
            // reroll redraws.
            let key = (fp(bg) | (fp(primary) << 24) | ((dark as u64) << 63)) ^ super::constellations::seed();
            if state.key.replace(key) != key {
                state.cache.clear();
            }
            let geom = state.cache.draw(renderer, bounds.size(), |frame| {
                let w = frame.width();
                let h = frame.height();
                // Master intensity — the whole backdrop runs at a
                // fraction of this on light so it stays a texture,
                // not a watermark fighting dark text.
                let lvl = if dark { 1.0 } else { 0.40 };

                // Base wash: the plain background falling to a darker
                // floor (no accent-tinted glow at the top: the owner
                // found it ugly, 2026-12-21).
                frame.fill_rectangle(
                    Point::ORIGIN,
                    frame.size(),
                    gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h))
                        .add_stop(0.0, bg)
                        .add_stop(0.55, bg)
                        .add_stop(1.0, mix(bg, iced::Color::BLACK, if dark { 0.28 } else { 0.06 })),
                );

                // SF1 boss constellations: stick-figure lines with a
                // dot per star, sized by magnitude, the brightest
                // ones haloed. Five slots spread over the window;
                // which constellation lands where is picked once per
                // launch.
                let slots = [
                    (Point::new(w * 0.15, h * 0.36), h * 0.40, 1.0),
                    (Point::new(w * 0.86, h * 0.62), h * 0.34, 0.9),
                    (Point::new(w * 0.45, h * 0.20), h * 0.22, 0.7),
                    (Point::new(w * 0.34, h * 0.78), h * 0.24, 0.75),
                    (Point::new(w * 0.70, h * 0.40), h * 0.26, 0.8),
                ];
                let all = super::constellations::ALL;
                for (&i, &(at, s, boost)) in super::constellations::picks(slots.len()).iter().zip(&slots) {
                    draw_constellation(frame, &all[i], at, s, iced::Color { a: lvl * boost, ..primary });
                }

                let glow = move |a: f32| iced::Color { a: a * lvl, ..primary };

                // Heartbeat traces, after the MMSF2 title screen's
                // EM wave: each runs solid in from a window edge,
                // flat, one beat — down, up to
                // a tall peak, down past the baseline, back up — then
                // flat again to a glowing node dot. Every diagonal
                // has the same steepness, like a monitor trace. Two
                // of them, short, one from each side.
                let heartbeat = |frame: &mut canvas::Frame, y: f32, dir: f32, a: f32| {
                    let amp = h * 0.05;
                    // Beat steps as rises in units of amp (up = +);
                    // every step's run is |rise| / SLOPE.
                    const SLOPE: f32 = 2.4;
                    const STEPS: [f32; 4] = [-1.0, 2.4, -1.9, 0.5];
                    let x_at = |d: f32| if dir > 0.0 { d } else { w - d };
                    let beat_at = w * 0.04;
                    let mut pts = vec![Point::new(x_at(0.0), y), Point::new(x_at(beat_at), y)];
                    let (mut d, mut lift) = (beat_at, 0.0);
                    for rise in STEPS {
                        d += rise.abs() * amp / SLOPE;
                        lift += rise;
                        pts.push(Point::new(x_at(d), y - lift * amp));
                    }
                    let end = Point::new(x_at(d + w * 0.05), y);
                    pts.push(end);
                    let line = Path::new(|b| {
                        b.move_to(pts[0]);
                        for p in &pts[1..] {
                            b.line_to(*p);
                        }
                    });
                    for (width, alpha) in [(6.0, a * 0.25), (1.5, a)] {
                        frame.stroke(
                            &line,
                            Stroke {
                                style: Style::Solid(glow(alpha)),
                                width,
                                line_join: canvas::LineJoin::Round,
                                ..Stroke::default()
                            },
                        );
                    }
                    frame.fill(&Path::circle(end, amp * 0.22), glow(a * 0.25));
                    frame.fill(&Path::circle(end, 3.5), glow((a * 2.2).min(1.0)));
                };
                heartbeat(frame, h * 0.74, 1.0, 0.15);
                heartbeat(frame, h * 0.38, -1.0, 0.11);

                // Twinkle stars — four-point sparkles with a soft
                // core, scattered in the corners the constellations
                // leave open.
                let sparkle = |frame: &mut canvas::Frame, c: Point, r: f32, a: f32| {
                    let k = r * 0.22;
                    let star = Path::new(|b| {
                        b.move_to(Point::new(c.x, c.y - r));
                        b.line_to(Point::new(c.x + k, c.y - k));
                        b.line_to(Point::new(c.x + r, c.y));
                        b.line_to(Point::new(c.x + k, c.y + k));
                        b.line_to(Point::new(c.x, c.y + r));
                        b.line_to(Point::new(c.x - k, c.y + k));
                        b.line_to(Point::new(c.x - r, c.y));
                        b.line_to(Point::new(c.x - k, c.y - k));
                        b.close();
                    });
                    frame.fill(&Path::circle(c, r * 0.9), glow(a * 0.18));
                    frame.fill(&star, glow(a));
                };
                sparkle(frame, Point::new(w * 0.90, h * 0.16), 11.0, 0.30);
                sparkle(frame, Point::new(w * 0.94, h * 0.27), 6.0, 0.22);
                sparkle(frame, Point::new(w * 0.855, h * 0.30), 4.5, 0.18);
                sparkle(frame, Point::new(w * 0.10, h * 0.82), 9.0, 0.26);
                sparkle(frame, Point::new(w * 0.16, h * 0.90), 5.0, 0.18);
                sparkle(frame, Point::new(w * 0.28, h * 0.08), 6.0, 0.20);
                sparkle(frame, Point::new(w * 0.60, h * 0.90), 7.0, 0.22);
                sparkle(frame, Point::new(w * 0.54, h * 0.40), 4.0, 0.16);
            });
            vec![geom]
        }
    }

    Canvas::new(Backdrop).width(Length::Fill).height(Length::Fill).into()
}

/// The header ornament (in place of the old hexagon burst): a
/// Brother Band link — a zigzag chain of four-point stars (the
/// backdrop's sparkle) joined by link lines, laid out like the old
/// hexagon burst. The lead star burns hot (halo + bright core + rim),
/// the next two are dimmer fills, the rest fade through bare outlines, and a short trace carries on to the
/// right into a node dot. Decorative only; `height` pins the canvas
/// so it slots into the nav row without affecting the strip's height.
pub fn brother_band<'a, M: 'a>(height: f32) -> Element<'a, M> {
    use iced::widget::canvas::{self, Canvas, Path, Stroke, Style};
    use iced::{Point, Rectangle, Renderer};

    /// Nodes in the chain.
    const COUNT: usize = 6;
    /// Run of the trace past the last node, including its end dot.
    const TRACE: f32 = 26.0;

    fn radius(height: f32) -> f32 {
        height / 4.4
    }
    fn step(height: f32) -> f32 {
        radius(height) * 3.0
    }

    struct Band {
        height: f32,
    }

    impl<M> canvas::Program<M> for Band {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &Renderer,
            theme: &Theme,
            bounds: Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<canvas::Geometry> {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            let primary = theme.palette().primary;
            let col = |a: f32| iced::Color { a, ..primary };
            let cy = bounds.height / 2.0;
            let r = radius(self.height);
            let off = r * 0.75;
            let center = |i: usize| {
                Point::new(
                    r * 1.6 + step(self.height) * i as f32,
                    cy + if i.is_multiple_of(2) { off } else { -off },
                )
            };
            // Link strength per node, lead first.
            let strength = |i: usize| (1.0 - 0.17 * i as f32).max(0.15);

            // Links rim to rim (so they never show through a bare
            // ring), each as bright as the dimmer of its two ends.
            for i in 0..COUNT - 1 {
                let (a, b) = (center(i), center(i + 1));
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let len = (dx * dx + dy * dy).sqrt();
                // Links meet the stars between arm tips and waist.
                let trim = r * 0.75;
                let (ux, uy) = (dx / len * trim, dy / len * trim);
                frame.stroke(
                    &Path::line(Point::new(a.x + ux, a.y + uy), Point::new(b.x - ux, b.y - uy)),
                    Stroke {
                        style: Style::Solid(col(0.6 * strength(i + 1))),
                        width: 1.5,
                        ..Stroke::default()
                    },
                );
            }
            // Trace out of the last node: back to the centerline,
            // then on to an end dot.
            let last = center(COUNT - 1);
            let x0 = last.x + r * 1.35;
            let end = Point::new(x0 + TRACE - 3.0, cy);
            let trace = Path::new(|b| {
                b.move_to(Point::new(x0, last.y));
                b.line_to(Point::new(x0 + (last.y - cy).abs(), cy));
                b.line_to(end);
            });
            frame.stroke(
                &trace,
                Stroke {
                    style: Style::Solid(col(0.4)),
                    width: 1.5,
                    ..Stroke::default()
                },
            );
            frame.fill(&Path::circle(end, 2.0), col(0.75));

            // Four-point star, arm tips at `r * 1.35` so it reads as
            // big as the old round node; a fuller waist than the
            // backdrop's so the bare outlines still read as stars.
            let star = |c: Point| {
                let (tip, k) = (r * 1.35, r * 0.38);
                Path::new(|b| {
                    b.move_to(Point::new(c.x, c.y - tip));
                    b.line_to(Point::new(c.x + k, c.y - k));
                    b.line_to(Point::new(c.x + tip, c.y));
                    b.line_to(Point::new(c.x + k, c.y + k));
                    b.line_to(Point::new(c.x, c.y + tip));
                    b.line_to(Point::new(c.x - k, c.y + k));
                    b.line_to(Point::new(c.x - tip, c.y));
                    b.line_to(Point::new(c.x - k, c.y - k));
                    b.close();
                })
            };
            for i in 0..COUNT {
                let c = center(i);
                match i {
                    0 => {
                        frame.fill(&Path::circle(c, r * 1.5), col(0.14));
                        frame.fill(&star(c), mix(primary, iced::Color::WHITE, 0.25));
                        frame.stroke(
                            &star(c),
                            Stroke {
                                style: Style::Solid(mix(primary, iced::Color::WHITE, 0.6)),
                                width: 1.2,
                                ..Stroke::default()
                            },
                        );
                    }
                    1 => frame.fill(&star(c), col(0.85)),
                    2 => frame.fill(&star(c), col(0.45)),
                    _ => frame.stroke(
                        &star(c),
                        Stroke {
                            style: Style::Solid(col((0.55 - 0.13 * (i - 3) as f32).max(0.15))),
                            width: 1.3,
                            line_join: canvas::LineJoin::Round,
                            ..Stroke::default()
                        },
                    ),
                }
            }

            vec![frame.into_geometry()]
        }
    }

    let w = radius(height) * 1.6 + step(height) * (COUNT - 1) as f32 + radius(height) * 1.35 + TRACE;
    Canvas::new(Band { height })
        .width(Length::Fixed(w))
        .height(Length::Fixed(height))
        .into()
}

/// The top accent strip, rendered under the HUD bar.
pub fn hud_scanline_top<'a, M: 'a>() -> Element<'a, M> {
    hud_scanline(crate::ui::theme::is_gay_time().then(|| flag_background(&crate::ui::theme::rainbow_flag_stops())))
}

/// The bottom-edge accent strip.
pub fn hud_scanline_bottom<'a, M: 'a>() -> Element<'a, M> {
    hud_scanline(crate::ui::theme::is_gay_time().then(|| flag_background(&crate::ui::theme::trans_flag_stops())))
}

/// A flat left→right linear gradient through `stops`, packaged as a
/// `Background` ready to drop into a scanline override.
fn flag_background(stops: &[(f32, iced::Color)]) -> iced::Background {
    iced::Background::Gradient(iced::Gradient::Linear(stops.iter().fold(
        iced::gradient::Linear::new(std::f32::consts::FRAC_PI_2),
        |grad, &(offset, color)| grad.add_stop(offset, color),
    )))
}

/// Shared 3-px divider, filled by the live theme's primary color or a seasonal override.
fn hud_scanline<'a, M: 'a>(override_bg: Option<iced::Background>) -> Element<'a, M> {
    container(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(3.0)),
    )
    .width(Length::Fill)
    .height(Length::Fixed(3.0))
    .style(move |theme: &Theme| iced::widget::container::Style {
        background: Some(override_bg.unwrap_or_else(|| iced::Background::Color(theme.palette().primary))),
        ..Default::default()
    })
    .into()
}

/// One of the dark theme's panel frame numbers the Debug tab's
/// sliders tune live (this run only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelLook {
    /// The glow's strength (the shadow's alpha). 0.28 until the owner
    /// found it too strong (2026-12-21); 0.20 after trying the slider.
    Glow,
    /// The glow's size (shadow blur, px).
    GlowSize,
    /// The frame line's opacity.
    Border,
    /// The frame line's width (px).
    BorderWidth,
}

impl PanelLook {
    pub const ALL: [PanelLook; 4] = [PanelLook::Glow, PanelLook::GlowSize, PanelLook::Border, PanelLook::BorderWidth];

    /// The shipped value.
    pub const fn default_value(self) -> f32 {
        match self {
            PanelLook::Glow => 0.20,
            PanelLook::GlowSize => 16.0,
            PanelLook::Border => 0.65,
            PanelLook::BorderWidth => 1.5,
        }
    }

    /// The slider's range and step.
    pub const fn range(self) -> (f32, f32, f32) {
        match self {
            PanelLook::Glow => (0.0, 0.6, 0.01),
            PanelLook::GlowSize => (0.0, 48.0, 1.0),
            PanelLook::Border => (0.0, 1.0, 0.01),
            PanelLook::BorderWidth => (0.0, 4.0, 0.25),
        }
    }

    fn slot(self) -> &'static std::sync::atomic::AtomicU32 {
        &PANEL_LOOK[self as usize]
    }

    /// The value [`panel`] draws with now.
    pub fn get(self) -> f32 {
        let bits = self.slot().load(std::sync::atomic::Ordering::Relaxed);
        if bits == u32::MAX {
            self.default_value()
        } else {
            f32::from_bits(bits)
        }
    }

    /// Sets the value [`panel`] draws with (Debug tab).
    pub fn set(self, v: f32) {
        self.slot().store(v.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
}

/// f32 bits per [`PanelLook`]; `u32::MAX` = the shipped value.
static PANEL_LOOK: [std::sync::atomic::AtomicU32; 4] = [
    std::sync::atomic::AtomicU32::new(u32::MAX),
    std::sync::atomic::AtomicU32::new(u32::MAX),
    std::sync::atomic::AtomicU32::new(u32::MAX),
    std::sync::atomic::AtomicU32::new(u32::MAX),
];

/// HUD frame for inline cards (empty-state hints, lobby side
/// panels, settings groups). The full Legacy Collection treatment:
/// accent-cast plate, glowing accent frame, tech-radius corners —
/// the PET menu's framed panels, not CSS rectangles.
pub fn panel(theme: &Theme) -> iced::widget::container::Style {
    let p = theme.extended_palette();
    let bg = theme.palette().background;
    let text = theme.palette().text;
    let primary = theme.palette().primary;
    // Slightly lifted plate. On dark, lift through [`plate_lift`]
    // so the card reads above the body without taking on the
    // accent's hue — the green lives in the frame, not the fill.
    // On light, go toward white so the card looks like paper on
    // parchment.
    let plate = if p.is_dark {
        mix(bg, plate_lift(theme), 0.12)
    } else {
        mix(bg, iced::Color::WHITE, 0.4)
    };
    iced::widget::container::Style {
        background: Some(iced::Background::Color(plate)),
        text_color: Some(text),
        border: iced::Border {
            radius: tech_radius(14.0),
            width: if p.is_dark { PanelLook::BorderWidth.get() } else { 1.5 },
            color: iced::Color {
                a: if p.is_dark { PanelLook::Border.get() } else { 0.45 },
                ..primary
            },
        },
        // On dark the shadow is the frame's accent glow (centered,
        // no offset — light radiating off the border, not a drop
        // shadow). Light theme keeps a soft black drop; a colored
        // glow on a pale page reads as smudge.
        shadow: if p.is_dark {
            iced::Shadow {
                color: iced::Color { a: PanelLook::Glow.get(), ..primary },
                offset: iced::Vector::new(0.0, 0.0),
                blur_radius: PanelLook::GlowSize.get(),
            }
        } else {
            iced::Shadow {
                color: iced::Color {
                    a: 0.18,
                    ..iced::Color::BLACK
                },
                offset: iced::Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            }
        },
        snap: false,
    }
}

/// The scaffolding every modal overlay shares: `panel` (already
/// pop-animated by the caller if it animates) wrapped in a
/// click-swallowing mouse_area and centered, stacked over a dim
/// backdrop wash at `backdrop_alpha` (callers scale their resting
/// alpha by the open-transition's progress so the dim fades with
/// the panel). `dismiss`, when armed, closes the modal on a
/// backdrop click — pass `None` while the modal is animating out
/// so a click mid-fade can't re-fire the close (and for modals
/// that must not be click-dismissed at all). The layer is opaque to
/// the mouse, so nothing under it hovers (tooltips, hover styles).
///
/// Content sliding in beneath it floats in iced's overlay layers while
/// it moves, and iced draws those depth by depth: a slide nested in
/// another slide (the save editor's panes inside the save body's
/// slide-up) floats a level deeper, and every deeper level draws over
/// every shallower one. So the modal floats [`MODAL_DEPTH`] levels
/// deep, below any nesting the app has, and at each level it ranks
/// above plain floats (iced ranks a float's overlay by its scale and
/// sorts equal ranks in no fixed order). Each level's 1e-5 scale is
/// invisible.
pub fn modal_layer<'a, M: Clone + 'a>(
    panel: Element<'a, M>,
    backdrop_alpha: f32,
    swallow: M,
    dismiss: Option<M>,
) -> Element<'a, M> {
    let placement = container(sweeten::widget::mouse_area(panel).on_press(move |_| swallow.clone()))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let mut backdrop = sweeten::widget::mouse_area(
        container(iced::widget::Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(crate::ui::anim::backdrop_style(backdrop_alpha)),
    );
    if let Some(m) = dismiss {
        backdrop = backdrop.on_press(move |_| m.clone());
    }
    let mut layer = iced::widget::opaque(iced::widget::stack![Element::from(backdrop), Element::from(placement)]);
    for _ in 0..MODAL_DEPTH {
        layer = iced::widget::float(layer).scale(1.00001).into();
    }
    layer
}

/// How many overlay levels deep [`modal_layer`] draws: past the
/// deepest nesting of slides under a modal (the Play tab nests a few).
const MODAL_DEPTH: usize = 8;

/// Top-aligned side cards with a gap for the splitter and its VS badge.
/// The panel fills are supplied in left-to-right order.
pub(crate) fn matchup_pane_with_fills<'a, M: 'a>(
    left: Element<'a, M>,
    right: Element<'a, M>,
    fills: [iced::Color; 2],
) -> Element<'a, M> {
    let sides_row = row![left, right].spacing(56).align_y(Alignment::Start);
    container(
        iced::widget::Stack::new()
            .push(
                container(sides_row)
                    .padding(crate::ui::style::PANE_PADDING)
                    .width(Length::Fill),
            )
            .push_under(vs_splitter(fills)),
    )
    .width(Length::Fill)
    .style(pane)
    .into()
}

/// Opaque lobby fills, listed in DS firmware palette order.
pub(crate) fn matchup_player_fill(index: Option<u8>) -> Option<iced::Color> {
    const FILLS: [u32; sango_net_protocol::control::DS_FIRMWARE_COLOR_COUNT as usize] = [
        0x3c4349, // Greyish Blue
        0x472c1b, // Brown
        0x5e272b, // Red
        0x913c91, // Light Pink
        0x604725, // Orange
        0x5d5924, // Yellow
        0x4d6025, // Lime
        0x256025, // Light Green
        0x183e25, // Dark Green
        0x36644b, // Turquoise
        0x2f596b, // Light Blue
        0x22375e, // Blue
        0x161638, // Dark Blue
        0x3f1f50, // Dark Purple
        0x542359, // Light Purple
        0x602547, // Dark Pink
    ];
    let &rgb = FILLS.get(usize::from(index?))?;
    Some(iced::Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

/// Full-height "VS" splitter: paints a near-vertical band in the
/// body background color through the middle of its bounds so that,
/// when layered behind a padded row of content via
/// `Stack::push_under`, the pane reads as sliced diagonally in
/// half — the body surface peeking through the cut. "VS" sits
/// centered on the band.
///
/// Width and height are both [`Length::Fill`]; the splitter sizes
/// itself to whatever the layered content needs, so the cut
/// reaches the pane's top and bottom edges automatically. See
/// [`matchup_pane`] for the layout pattern.
fn vs_splitter<'a, M: 'a>(fills: [iced::Color; 2]) -> Element<'a, M> {
    use iced::widget::canvas::{Canvas, Frame, LineCap, Path, Stroke, Style};
    use iced::{Point, Rectangle, Renderer};

    /// Thickness of the cut, perpendicular to the band axis. Half
    /// the inter-pane gap so the slice reads as slimmer than the
    /// gaps separating sibling panes — a hairline, not a chasm.
    const BAND_W: f32 = PANE_GAP / 2.0;
    /// Horizontal offset of each band endpoint from the canvas
    /// center. Small relative to typical pane heights so the cut
    /// leans gently rather than racing across the pane — the
    /// "shallow gradient" close-to-vertical look.
    const TILT: f32 = 14.0;
    /// Distance the band extends past the canvas top/bottom edges
    /// before the butt cap kicks in. Has to be > a couple of pixels
    /// or anti-aliasing leaves a soft tapered edge that reads as
    /// the slash trailing off short of the pane border.
    const OVERSHOOT: f32 = 16.0;
    /// "V" / "S" glyph box: per-letter width and cap height of the
    /// hand-drawn letterforms. Roughly what the old 18px font-rendered
    /// glyphs occupied.
    const GLYPH_W: f32 = 10.0;
    const GLYPH_H: f32 = 12.0;
    /// Stroke weight of the letterforms — heavy, keeping the "Black"
    /// weight look of the old font-rendered glyphs.
    const GLYPH_T: f32 = 2.8;
    /// Italic shear: horizontal offset per unit of height above the
    /// glyph's vertical center (≈12°, matching Noto's italic angle).
    const SLANT: f32 = 0.21;
    /// Radius of the body-bg-colored circle that the "VS" sits
    /// inside. Sized so the glyph pair has a comfortable margin
    /// to the rim; the circle merges seamlessly with the band
    /// (same color), reading as a node bulging out of the cut.
    const BADGE_R: f32 = 18.0;
    /// Half the horizontal spread between the V and S glyph
    /// centers. Less than the glyph width so the letter boxes
    /// overlap diagonally — the pair reads as one stamped "VS"
    /// mark — but enough that a hairline channel, parallel to
    /// the cut, stays open between the V's stem and the S's
    /// top bar.
    const GLYPH_DX: f32 = 4.0;
    /// Half the vertical stagger between the V and S glyph
    /// centers. V sits above center, S sits below, giving the
    /// pair a fighting-game-style diagonal stack.
    const GLYPH_DY: f32 = 3.0;

    struct VsDiagonal([iced::Color; 2]);

    impl<M> iced::widget::canvas::Program<M> for VsDiagonal {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &Renderer,
            theme: &Theme,
            bounds: Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<iced::widget::canvas::Geometry> {
            let mut frame = Frame::new(renderer, bounds.size());
            let cx = bounds.width / 2.0;
            let w = bounds.width;
            let h = bounds.height;

            // Match the plate's rounded outer corners.
            const PANE_RADIUS: f32 = 4.0;
            let [left_fill, right_fill] = self.0;
            let left = Path::new(|p| {
                // Start on the top edge, just right of the
                // top-left arc; trace the top edge to the
                // diagonal, down the diagonal, along the bottom
                // edge to the bottom-left arc, then round the two
                // outer corners on the way back up.
                p.move_to(Point::new(PANE_RADIUS, 0.0));
                p.line_to(Point::new(cx + TILT, 0.0));
                p.line_to(Point::new(cx - TILT, h));
                p.line_to(Point::new(PANE_RADIUS, h));
                p.arc_to(Point::new(0.0, h), Point::new(0.0, 0.0), PANE_RADIUS);
                p.arc_to(Point::new(0.0, 0.0), Point::new(w, 0.0), PANE_RADIUS);
                p.close();
            });
            frame.fill(&left, left_fill);
            let right = Path::new(|p| {
                p.move_to(Point::new(w - PANE_RADIUS, 0.0));
                p.line_to(Point::new(cx + TILT, 0.0));
                p.line_to(Point::new(cx - TILT, h));
                p.line_to(Point::new(w - PANE_RADIUS, h));
                p.arc_to(Point::new(w, h), Point::new(w, 0.0), PANE_RADIUS);
                p.arc_to(Point::new(w, 0.0), Point::new(0.0, 0.0), PANE_RADIUS);
                p.close();
            });
            frame.fill(&right, right_fill);

            // Body-bg-colored band so the pane plate reads as
            // cut, with the page surface showing through. The
            // band has to share the polygons' slope, otherwise
            // the visible diagonals diverge — at the canvas edges
            // the band's centerline would land short of the
            // polygon corner. So extrapolate the polygon line
            // (cx±TILT at y=0/h) out to y=±OVERSHOOT, picking up
            // an extra horizontal swing of `slash_extra` at each
            // end. Butt caps land outside the canvas; visibly the
            // cut meets (and continues past) the pane edges.
            let body_bg = theme.palette().background;
            let slash_extra = TILT * 2.0 * OVERSHOOT / h;
            let line = Path::line(
                Point::new(cx + TILT + slash_extra, -OVERSHOOT),
                Point::new(cx - TILT - slash_extra, h + OVERSHOOT),
            );
            frame.stroke(
                &line,
                Stroke {
                    style: Style::Solid(body_bg),
                    width: BAND_W,
                    line_cap: LineCap::Butt,
                    ..Default::default()
                },
            );

            // Body-bg-colored circle the "VS" sits in. Same color
            // as the band so the two visually fuse into one shape:
            // a slim cut through the pane with a wider node where
            // the badge sits.
            let badge = Path::circle(Point::new(cx, h / 2.0), BADGE_R);
            frame.fill(&badge, body_bg);

            // V upper-left of center, S lower-right of center —
            // the cut runs diagonally between them. The letterforms
            // are hand-traced filled polygons, sheared for the
            // italic lean: none of the bundled Noto faces carry a
            // Black Italic, and two letters aren't worth shipping
            // one for. Heavy and leaned-over so the pair still
            // reads as a fighting-game splash stamped on the slash.
            let cy = h / 2.0;
            let color = muted_color(theme);
            // Outline points are in glyph-local coordinates: origin
            // at the letter's center, y down. The shear leans the
            // top of each letter to the right; horizontal edges stay
            // horizontal, as in a real italic.
            let glyph = |outline: &[(f32, f32)], gx: f32, gy: f32| {
                Path::new(|p| {
                    let mut pts = outline.iter().map(|&(x, y)| Point::new(gx + x - y * SLANT, gy + y));
                    p.move_to(pts.next().unwrap());
                    for pt in pts {
                        p.line_to(pt);
                    }
                    p.close();
                })
            };
            let (gl, gr, gt, gb) = (-GLYPH_W / 2.0, GLYPH_W / 2.0, -GLYPH_H / 2.0, GLYPH_H / 2.0);

            // The V is two thick diagonal strokes meeting in a
            // point. `vt` is the stroke's horizontal cut where it
            // meets the top edge (perpendicular thickness GLYPH_T
            // over the cosine of the stroke's lean); the inner
            // edges run parallel to the outer ones and meet at
            // `apex_y`, leaving a small triangular counter.
            let vt = GLYPH_T * (GLYPH_W / 2.0).hypot(GLYPH_H) / GLYPH_H;
            let v = glyph(
                &[
                    (gl, gt),
                    (gl + vt, gt),
                    (0.0, gt + GLYPH_H * (gr - vt) / gr),
                    (gr - vt, gt),
                    (gr, gt),
                    (0.0, gb),
                ],
                cx - GLYPH_DX,
                cy - GLYPH_DY,
            );
            frame.fill(&v, color);

            // The S is the blocky three-bars-and-two-notches
            // digital form — top aperture opening right, bottom
            // aperture opening left, like the letter. Angular
            // rather than curved both because tracing a curved S
            // by hand is fiddly and because blocky suits the
            // splash style.
            let s = glyph(
                &[
                    (gr, gt),
                    (gr, gt + GLYPH_T),
                    (gl + GLYPH_T, gt + GLYPH_T),
                    (gl + GLYPH_T, -GLYPH_T / 2.0),
                    (gr, -GLYPH_T / 2.0),
                    (gr, gb),
                    (gl, gb),
                    (gl, gb - GLYPH_T),
                    (gr - GLYPH_T, gb - GLYPH_T),
                    (gr - GLYPH_T, GLYPH_T / 2.0),
                    (gl, GLYPH_T / 2.0),
                    (gl, gt),
                ],
                cx + GLYPH_DX,
                cy + GLYPH_DY,
            );
            frame.fill(&s, color);

            vec![frame.into_geometry()]
        }
    }

    Canvas::new(VsDiagonal(fills)).width(Length::Fill).height(Length::Fill).into()
}

/// Legacy colors for replay setups, HP traces, and their legends.
pub const FIELD_RED: iced::Color = iced::Color::from_rgb(0.85, 0.22, 0.28);
pub const FIELD_BLUE: iced::Color = iced::Color::from_rgb(0.18, 0.40, 0.85);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_fills_use_opaque_colors_in_firmware_order() {
        for (index, (r, g, b)) in [(0, (0x3c, 0x43, 0x49)), (2, (0x5e, 0x27, 0x2b)), (11, (0x22, 0x37, 0x5e))] {
            assert_eq!(matchup_player_fill(Some(index)), Some(iced::Color::from_rgb8(r, g, b)));
        }
        assert_eq!(matchup_player_fill(Some(16)), None);
        assert_eq!(matchup_player_fill(None), None);
    }
}
