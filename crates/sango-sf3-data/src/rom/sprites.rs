//! The picture decoders: card pictures, card-sized sprites, the menus'
//! sprite files and their cells, and the list icon.

/// A card-sized picture in a sprite file (four u32 offsets: tiles,
/// palettes, frames, cells): 64 tiles from `first` laid out as a Standard
/// card picture, in palette `palette`; colour 0 see-through.
pub(super) fn sprite_card(data: &[u8], first: usize, palette: usize) -> Option<Picture> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (tiles_at, palettes_at) = (word(0)?, word(4)?);
    let header = word(tiles_at + 4)?;
    let start = tiles_at + header + first * 32;
    let tiles = data.get(start..start + 64 * 32)?;
    let palette = data.get(palettes_at + 4 + 32 * palette..palettes_at + 4 + 32 * (palette + 1))?;
    let mut with_header = vec![0u8; 12];
    with_header.extend_from_slice(tiles);
    let mut img = picture(&with_header, palette)?;
    let c = u16::from_le_bytes([palette[0], palette[1]]) as u32;
    let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
    let clear = [channel(0), channel(5), channel(10)];
    for p in img.pixels_mut() {
        if p.0[..3] == clear {
            p.0[3] = 0;
        }
    }
    Some(img)
}

/// Split a picture's side into sprite-sized runs, largest first.
fn split(mut n: u32) -> Vec<u32> {
    let mut out = vec![];
    for size in [64, 32, 16, 8] {
        while n >= size {
            out.push(size);
            n -= size;
        }
    }
    out
}

/// The sprites a picture's tiles fill, in tile order: rows of pieces,
/// each `split` both ways. The DS draws neither 64x16 nor 64x8, so those
/// pieces are two 32-wide sprites; a 16x64 piece is two 32-tall ones.
fn sprites(width: u32, height: u32) -> Vec<(u32, u32, u32, u32)> {
    const DRAWABLE: [(u32, u32); 12] = [
        (8, 8),
        (16, 16),
        (32, 32),
        (64, 64),
        (16, 8),
        (32, 8),
        (32, 16),
        (64, 32),
        (8, 16),
        (8, 32),
        (16, 32),
        (32, 64),
    ];
    let mut out = vec![];
    let mut y = 0;
    for h in split(height) {
        let mut x = 0;
        for w in split(width) {
            if DRAWABLE.contains(&(w, h)) {
                out.push((x, y, w, h));
            } else if w == 64 {
                out.extend([(x, y, 32, h), (x + 32, y, 32, h)]);
            } else {
                out.extend([(x, y, w, 32), (x, y + 32, w, 32)]);
            }
            x += w;
        }
        y += h;
    }
    out
}

/// A card picture: a 12-byte header, then 4-bit 8x8 tiles (low nibble
/// left) filling [`sprites`] of a size the tile count gives, coloured
/// by a 16-colour BGR555 palette. A count of twice a size's is two
/// frames, of which the first is the picture. Cropped to the part the
/// game shows (as the RE notes' reference shots have it).
pub(crate) fn picture(tiles: &[u8], palette: &[u8]) -> Option<image::RgbaImage> {
    let tiles = tiles.get(12..)?;
    let count = tiles.len() / 32;
    // (picture, shown part: x, y, width, height)
    let sizes = [
        (64, (72, 56), (0, 0, 72, 54)),
        (108, (96, 72), (3, 2, 90, 68)),
        (154, (112, 88), (2, 2, 108, 84)),
    ];
    let &(_, (width, height), (cx, cy, cw, ch)) = sizes.iter().find(|(n, ..)| count == *n || count == 2 * *n)?;
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = u16::from_le_bytes(palette.get(2 * i..2 * i + 2)?.try_into().unwrap()) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            Some(image::Rgba([channel(0), channel(5), channel(10), 0xff]))
        })
        .collect::<Option<_>>()?;
    let mut img = image::RgbaImage::new(width, height);
    let mut tile = 0;
    for (x0, y0, w, h) in sprites(width, height) {
        for ty in 0..h / 8 {
            for tx in 0..w / 8 {
                let data = tiles.get(tile * 32..tile * 32 + 32)?;
                for y in 0..8 {
                    for x in 0..8 {
                        let byte = data[(y * 4 + x / 2) as usize];
                        let v = if x & 1 == 1 { byte >> 4 } else { byte & 0xf };
                        img.put_pixel(x0 + tx * 8 + x, y0 + ty * 8 + y, colours[v as usize]);
                    }
                }
                tile += 1;
            }
        }
    }
    Some(image::imageops::crop_imm(&img, cx, cy, cw, ch).to_image())
}

/// The list icon: the picture at half size, 36 px wide (36x27 for the
/// 72x54 art), the size the folder rows draw it at, one pixel for one.
pub(super) fn icon(picture: &image::RgbaImage) -> image::RgbaImage {
    let scale = 36.0 / picture.width().max(picture.height()) as f32;
    let (w, h) = (
        (picture.width() as f32 * scale).round() as u32,
        (picture.height() as f32 * scale).round() as u32,
    );
    image::imageops::resize(picture, w, h, image::imageops::FilterType::Lanczos3)
}

/// The menus' sprite file (the element and property marks): a header of
/// offsets (tiles, palette, ...); the tile block opens with u16 tiles per
/// frame, u16 tile count, u32 header size, then a (u16 tile count, u16
/// first tile) pair per frame; the palette with u16 5, u16 1, then 16
/// BGR555 colours, the first transparent. Frames are 2 tiles wide.
pub(super) fn marks(data: &[u8]) -> Vec<image::RgbaImage> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let half = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize);
    let (Some(tiles_at), Some(palette_at)) = (word(0), word(4)) else {
        return vec![];
    };
    let Some(header_size) = word(tiles_at + 4) else {
        return vec![];
    };
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = half(palette_at + 4 + 2 * i).unwrap_or(0) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            image::Rgba([channel(0), channel(5), channel(10), if i == 0 { 0 } else { 0xff }])
        })
        .collect();
    let tiles = tiles_at + header_size;
    (0..10)
        .map_while(|frame| {
            let (count, first) = (half(tiles_at + 8 + 4 * frame)?, half(tiles_at + 10 + 4 * frame)?);
            let mut img = image::RgbaImage::new(16, (count / 2 * 8) as u32);
            for t in 0..count {
                let tile = data.get(tiles + (first + t) * 32..tiles + (first + t) * 32 + 32)?;
                for y in 0..8 {
                    for x in 0..8 {
                        let byte = tile[y * 4 + x / 2];
                        let v = if x & 1 == 1 { byte >> 4 } else { byte & 0xf };
                        img.put_pixel((t % 2 * 8 + x) as u32, (t / 2 * 8 + y) as u32, colours[v as usize]);
                    }
                }
            }
            Some(img)
        })
        .collect()
}

/// One cell of a menu sprite file (as [`marks`] reads the tiles and
/// palette), drawn with `frame`'s tiles. The cells section is a u16
/// count, u16 0 and a u32 offset per cell; a cell is 8-byte objects, the
/// first drawn on top: u8 tile (in 2-tile steps from the frame's first),
/// s8 x, s8 y, u8 size, u8 shape (the DS's), u8 flip (1 horizontal, 2
/// vertical), u8 last (bit 0 ends the cell), u8 tile high byte. Tiles run
/// row by row through an object.
pub(super) fn menu_sprite(data: &[u8], frame: usize, cell: usize) -> Option<image::RgbaImage> {
    menu_sprite_placed(data, frame, cell, 0).map(|(img, _)| img)
}

/// [`menu_sprite`] in palette `palette` (the file's palettes one after
/// the other), with where the cell's origin falls in the picture.
pub(super) fn menu_sprite_placed(
    data: &[u8],
    frame: usize,
    cell: usize,
    palette: usize,
) -> Option<(image::RgbaImage, (i32, i32))> {
    const SIZES: [[(i32, i32); 4]; 3] = [
        [(8, 8), (16, 16), (32, 32), (64, 64)],
        [(16, 8), (32, 8), (32, 16), (64, 32)],
        [(8, 16), (8, 32), (16, 32), (32, 64)],
    ];
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let half = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize);
    let (tiles_at, palette_at, cells_at) = (word(0)?, word(4)?, word(12)?);
    let tiles = tiles_at + word(tiles_at + 4)?;
    let first = half(tiles_at + 10 + 4 * frame)?;
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = half(palette_at + 4 + 32 * palette + 2 * i).unwrap_or(0) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            image::Rgba([channel(0), channel(5), channel(10), if i == 0 { 0 } else { 0xff }])
        })
        .collect();
    let mut at = cells_at + word(cells_at + 4 + 4 * cell)?;
    // (first tile, x, y, width, height, flip)
    let mut objects = vec![];
    loop {
        let o = data.get(at..at + 8)?;
        let (w, h) = *SIZES.get(o[4] as usize)?.get(o[3] as usize)?;
        let tile = first + 2 * (o[0] as usize | (o[7] as usize) << 8);
        objects.push((tile, o[1] as i8 as i32, o[2] as i8 as i32, w, h, o[5]));
        at += 8;
        if o[6] & 1 != 0 {
            break;
        }
    }
    let left = objects.iter().map(|o| o.1).min()?;
    let top = objects.iter().map(|o| o.2).min()?;
    let width = objects.iter().map(|o| o.1 + o.3).max()? - left;
    let height = objects.iter().map(|o| o.2 + o.4).max()? - top;
    let mut img = image::RgbaImage::new(width as u32, height as u32);
    for &(tile, x, y, w, h, flip) in objects.iter().rev() {
        for py in 0..h {
            for px in 0..w {
                let sx = if flip & 1 != 0 { w - 1 - px } else { px };
                let sy = if flip & 2 != 0 { h - 1 - py } else { py };
                let t = tile + (sy / 8 * (w / 8) + sx / 8) as usize;
                let byte = *data.get(tiles + t * 32 + (sy % 8 * 4 + sx % 8 / 2) as usize)?;
                let v = if sx & 1 == 1 { byte >> 4 } else { byte & 0xf };
                if v != 0 {
                    img.put_pixel((x - left + px) as u32, (y - top + py) as u32, colours[v as usize]);
                }
            }
        }
    }
    Some((img, (-left, -top)))
}

/// `picture` without its fully transparent edge rows and columns (the
/// sprite's objects are whole tiles; the art inside them is smaller: the
/// folder list's "E" is 11x11 in a 16x16 object).
pub(super) fn trim_transparent(picture: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = picture.dimensions();
    let opaque = |x: u32, y: u32| picture.get_pixel(x, y)[3] != 0;
    let cols: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| opaque(x, y))).collect();
    let rows: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
    match (cols.first(), cols.last(), rows.first(), rows.last()) {
        (Some(&l), Some(&r), Some(&t), Some(&b)) => {
            image::imageops::crop_imm(picture, l, t, r - l + 1, b - t + 1).to_image()
        }
        _ => picture.clone(),
    }
}

/// A menu sprite file's animation (the section at header word 2: u32
/// count, then a u32 offset per animation from the section; 4-byte steps
/// of u8 cell, u8 duration, u8 flags, u8 palette): its first step's cell
/// and palette.
pub(super) fn first_cell(data: &[u8], animation: usize) -> Option<(usize, usize)> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let section = word(8)?;
    if animation >= word(section)? {
        return None;
    }
    let step = section + word(section + 4 + 4 * animation)?;
    Some((*data.get(step)? as usize, *data.get(step + 3)? as usize))
}

/// A decoded picture.
pub type Picture = image::RgbaImage;
