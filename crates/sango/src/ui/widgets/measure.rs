//! Measured text widths.

/// How wide `content` is drawn on one line at `size` in `font`, shaped as
/// the text widget and the canvas shape it. Measure instead of counting
/// characters: a Japanese or Chinese one is about twice as wide as a
/// Latin one, so a count sizes a box for only one of the two.
pub fn text_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::Paragraph as _;

    iced_graphics::text::Paragraph::with_text(iced::advanced::Text {
        content,
        bounds: iced::Size::INFINITE,
        size: size.into(),
        line_height: iced::advanced::text::LineHeight::default(),
        font,
        align_x: iced::advanced::text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: iced::advanced::text::Shaping::default(),
        wrapping: iced::advanced::text::Wrapping::None,
    })
    .min_bounds()
    .width
}
