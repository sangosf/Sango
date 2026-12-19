//! Card and sprite pictures at whole-pixel scales: game pictures, card list
//! icons and their boxes, element icons and card marks.

use super::super::*;
use sweeten::widget::row;

/// A game picture's logical size, scaled as the element icons and card
/// marks are (owner, 2026-12-15): twice its pixels from 100 %, three
/// times from 175 %, whole screen pixels each.
pub fn game_picture_size(w: u32, h: u32) -> (f32, f32) {
    game_picture_size_down(w, h, 0)
}

/// [`game_picture_size`] `down` whole multiples smaller, never under 1×
/// (a small field's picture: the Overview's folder picker, owner,
/// 2026-12-16).
pub fn game_picture_size_down(w: u32, h: u32, down: u32) -> (f32, f32) {
    (sprite_side_down(w, down), sprite_side_down(h, down))
}

/// A game picture at [`game_picture_size`], nearest neighbour, on whole
/// screen pixels.
pub fn game_picture<'a, M: 'a>(picture: (u32, u32, iced_image::Handle)) -> Element<'a, M> {
    game_picture_down(picture, 0)
}

/// [`game_picture`] at [`game_picture_size_down`].
pub fn game_picture_down<'a, M: 'a>(picture: (u32, u32, iced_image::Handle), down: u32) -> Element<'a, M> {
    let (w, h, handle) = picture;
    let (width, height) = game_picture_size_down(w, h, down);
    crate::widgets::pixel_snap(
        iced_image::Image::new(handle)
            .width(Length::Fixed(width))
            .height(Length::Fixed(height))
            .filter_method(iced_image::FilterMethod::Nearest)
            .content_fit(ContentFit::Fill),
    )
}

/// How card art of `source` pixels is filtered when fit into a `fit`-sized
/// logical box: bilinear only when it is drawn smaller than its pixels,
/// nearest when it is drawn at native size or larger.
pub fn card_art_filter(source: (u32, u32), fit: (f32, f32)) -> iced_image::FilterMethod {
    let scale = crate::widgets::pixel_scale();
    let drawn = (fit.0 * scale / source.0.max(1) as f32).min(fit.1 * scale / source.1.max(1) as f32);
    if drawn < 1.0 - 1e-3 {
        iced_image::FilterMethod::Linear
    } else {
        iced_image::FilterMethod::Nearest
    }
}

/// Which of [`crate::editor::loaded::ART_ICON_FACTORS`] the list draws
/// card art at for the current display scale, and the whole multiple it
/// is drawn at (`sango_ui::widgets::card_art_level`).
fn art_icon_level() -> (usize, f32) {
    sango_ui::widgets::card_art_level()
}

/// The handle a chip's list icon draws: its card art at the size for the
/// current display scale when it has one, else its sprite icon.
pub fn chip_icon_handle(loaded: &OpenSave, id: usize) -> Option<iced_image::Handle> {
    match loaded.chip_art_icons.get(id) {
        Some(Some(icons)) => {
            // A size not made yet (the display scale changed): the list
            // is about to want it for every card, so make them all now.
            let level = art_icon_level().0;
            if !icons.has(level) {
                crate::editor::loaded::make_art_level(&loaded.chip_art_icons, level);
            }
            Some(icons[level].clone())
        }
        _ => loaded.chip_icons.get(id).cloned().flatten(),
    }
}

/// The one of card art's list icons (see
/// [`crate::editor::loaded::art_icons`]) drawn at the current display
/// scale.
pub fn art_icon_handle(icons: &crate::editor::loaded::ArtIcons) -> iced_image::Handle {
    icons[art_icon_level().0].clone()
}

/// The logical box a chip icon is drawn in: small sprites keep the
/// 28x28 box; card art icons take their pixel size at this scale.
pub fn chip_icon_box(loaded: &OpenSave) -> (f32, f32) {
    let (level, multiple) = art_icon_level();
    let scale = crate::widgets::pixel_scale();
    loaded
        .chip_art_icons
        .iter()
        .flatten()
        .find_map(|icons| sprite_dimensions(&icons[level]))
        .map(|(w, h)| (w as f32 * multiple / scale, h as f32 * multiple / scale))
        .unwrap_or((28.0, 28.0))
}

/// A chip's list icon in its [`chip_icon_box`], centred in a cell at
/// least 28x28 so rows keep the sprite rows' spacing when the art is
/// drawn smaller; empty (`None`) renders the bare cell so empty rows keep
/// the same height as filled ones.
pub(super) fn icon_element<M: 'static>(loaded: &OpenSave, chip_id: Option<usize>) -> Element<'static, M> {
    icon_cell(loaded, chip_id.and_then(|id| chip_icon_handle(loaded, id)))
}

/// A list icon's `handle` in the cell [`icon_element`] draws, for rows
/// whose art isn't a chip of the loaded game; `None` is the bare cell.
pub fn icon_cell<M: 'static>(loaded: &OpenSave, handle: Option<iced_image::Handle>) -> Element<'static, M> {
    let fit = chip_icon_box(loaded);
    let icon: Element<'static, M> = match handle {
        Some(h) => crate::widgets::pixel_snap(
            Image::new(h.clone())
                .width(Length::Fixed(fit.0))
                .height(Length::Fixed(fit.1))
                .filter_method(card_art_filter(sprite_dimensions(&h).unwrap_or((28, 28)), fit))
                .content_fit(ContentFit::Contain),
        ),
        None => Space::new().into(),
    };
    container(icon)
        .width(Length::Fixed(fit.0.max(28.0)))
        .height(Length::Fixed(fit.1.max(28.0)))
        .center_x(Length::Fixed(fit.0.max(28.0)))
        .center_y(Length::Fixed(fit.1.max(28.0)))
        .into()
}

/// 28×28 chip icon. Empty (`None`) renders a same-sized spacer so empty
/// rows keep the same height as filled ones.
pub fn chip_icon<'a>(loaded: &'a OpenSave, chip_id: Option<usize>) -> Element<'a, Action> {
    icon_element(loaded, chip_id)
}

/// A sprite handle's size in pixels (`None` for an undecoded one).
pub fn sprite_dimensions(h: &iced_image::Handle) -> Option<(u32, u32)> {
    match h {
        iced_image::Handle::Rgba { width, height, .. } => Some((*width, *height)),
        _ => None,
    }
}

/// The logical size that draws `source` sprite pixels at the whole
/// multiple that is at least native size, but 2 from 100% and 3 from
/// 175% (the owner's picks): 1x below 100%, 2x at 100% to 150%, 3x from
/// 175% to 300%, so nearest filtering keeps every pixel the same size at
/// any UI scale.
fn sprite_side(source: u32) -> f32 {
    sprite_side_down(source, 0)
}

/// [`sprite_side`] `down` whole multiples smaller, never under 1×.
fn sprite_side_down(source: u32, down: u32) -> f32 {
    let scale = crate::widgets::pixel_scale();
    let native = crate::widgets::whole_pixel_size(source, source as f32);
    let times: u32 = if scale >= 1.75 - 1e-3 {
        3
    } else if scale >= 1.0 - 1e-3 {
        2
    } else {
        return native;
    };
    let times = times.saturating_sub(down);
    // Stepped down to 1×: one screen pixel a sprite pixel, which at 125%
    // is smaller than `native` (that rounds up to reach the sprite's own
    // logical size, so 2×).
    if times <= 1 {
        return if down > 0 { source as f32 / scale } else { native };
    }
    let times = times as f32;
    native.max(crate::widgets::whole_pixel_size(source, source as f32 * times / scale))
}

/// A small sprite (element icon, card mark) at a whole-pixel scale.
fn sprite<M: 'static>(h: &iced_image::Handle) -> Element<'static, M> {
    let (w, h_px) = sprite_dimensions(h).unwrap_or((14, 14));
    crate::widgets::pixel_snap(
        Image::new(h.clone())
            .width(Length::Fixed(sprite_side(w)))
            .height(Length::Fixed(sprite_side(h_px)))
            .filter_method(iced_image::FilterMethod::Nearest)
            .content_fit(ContentFit::Fill),
    )
}

/// The logical width of [`element_cell`] and the gap between its icons:
/// the element plus the most marks any chip carries, whatever a row holds.
fn element_cell_size(loaded: &OpenSave) -> (f32, f32) {
    // Every element icon and mark of a game shares one size; take it
    // from any of them.
    let source = loaded
        .element_icons
        .values()
        .next()
        .and_then(sprite_dimensions)
        .map_or(14, |(w, _)| w);
    let side = sprite_side(source);
    let gap = side / source as f32 * 2.0;
    let slots = 1 + loaded.max_chip_marks;
    (slots as f32 * side + (slots - 1) as f32 * gap, gap)
}

/// The room a row's [`element_cell`] takes.
pub fn element_cell_width(loaded: &OpenSave) -> f32 {
    element_cell_size(loaded).0
}

/// The element icon and, after it, the chip's marks (Star Force's sword,
/// break and wind), all at one whole-pixel scale with a two-pixel gap.
/// The cell is as wide as the element plus the most marks any chip
/// carries, so the columns after stay lined up; rows without an element
/// keep the same width.
pub fn element_cell<M: 'static>(
    loaded: &OpenSave,
    element_id: Option<usize>,
    chip_id: Option<usize>,
) -> Element<'static, M> {
    let element = element_id.and_then(|id| loaded.element_icons.get(&id));
    let source = element
        .or_else(|| loaded.element_icons.values().next())
        .and_then(sprite_dimensions)
        .map_or(14, |(w, _)| w);
    let side = sprite_side(source);
    let (width, gap) = element_cell_size(loaded);
    let marks = chip_id.and_then(|id| loaded.chip_marks.get(id)).into_iter().flatten();
    let mut cell = row![].spacing(gap).align_y(Alignment::Center);
    cell = cell.push(match element {
        Some(h) => sprite(h),
        None => Space::new().width(Length::Fixed(side)).into(),
    });
    for h in marks {
        cell = cell.push(sprite(h));
    }
    container(cell).width(Length::Fixed(width)).into()
}
