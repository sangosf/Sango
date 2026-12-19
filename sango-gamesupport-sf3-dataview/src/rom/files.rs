//! The cart's files: the ARM9 image by RAM address, LZ11, the game's
//! archives and their message tables.

/// The cart image's ARM9 static binary, by RAM address.
pub(super) struct Arm9<'a> {
    pub(super) rom: &'a [u8],
}

impl Arm9<'_> {
    /// The whole ARM9 binary as the header places it.
    pub(super) fn code(&self) -> &[u8] {
        let word = |at: usize| {
            self.rom
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0) as usize
        };
        self.rom.get(word(0x20)..word(0x20) + word(0x2c)).unwrap_or(&[])
    }

    pub(super) fn get(&self, addr: u32) -> &[u8] {
        let word = |at: usize| {
            self.rom
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0)
        };
        let (offset, ram, len) = (word(0x20) as usize, word(0x28), word(0x2c) as usize);
        addr.checked_sub(ram)
            .filter(|at| (*at as usize) < len)
            .and_then(|at| self.rom.get(offset + at as usize..offset + len))
            .unwrap_or(&[])
    }
}

/// Nintendo LZ11 (type 0x11), as the message archives use it.
fn unlz11(src: &[u8]) -> Option<Vec<u8>> {
    let byte = |i: usize| src.get(i).copied();
    if byte(0)? != 0x11 {
        return None;
    }
    let (mut size, mut pos) = (
        byte(1)? as usize | (byte(2)? as usize) << 8 | (byte(3)? as usize) << 16,
        4,
    );
    if size == 0 {
        size = u32::from_le_bytes(src.get(4..8)?.try_into().unwrap()) as usize;
        pos = 8;
    }
    let mut out = Vec::with_capacity(size);
    while out.len() < size {
        let flags = byte(pos)?;
        pos += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (0x80 >> bit) == 0 {
                out.push(byte(pos)?);
                pos += 1;
                continue;
            }
            let b0 = byte(pos)? as usize;
            let (count, disp) = match b0 >> 4 {
                0 => {
                    let (b1, b2) = (byte(pos + 1)? as usize, byte(pos + 2)? as usize);
                    pos += 3;
                    (((b0 & 0xf) << 4 | b1 >> 4) + 0x11, ((b1 & 0xf) << 8 | b2) + 1)
                }
                1 => {
                    let (b1, b2, b3) = (byte(pos + 1)? as usize, byte(pos + 2)? as usize, byte(pos + 3)? as usize);
                    pos += 4;
                    (((b0 & 0xf) << 12 | b1 << 4 | b2 >> 4) + 0x111, ((b2 & 0xf) << 8 | b3) + 1)
                }
                n => {
                    let b1 = byte(pos + 1)? as usize;
                    pos += 2;
                    (n + 1, ((b0 & 0xf) << 8 | b1) + 1)
                }
            };
            for _ in 0..count {
                out.push(*out.get(out.len().checked_sub(disp)?)?);
            }
        }
    }
    out.truncate(size);
    Some(out)
}

/// One entry of one of the game's archives: a table of (offset, size)
/// words, a size with bit 31 set being LZ11 that runs to the next
/// entry's offset.
pub(super) fn archive_entry(archive: &[u8], index: usize) -> Option<Vec<u8>> {
    let word = |at: usize| archive.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let count = word(0)? as usize / 8;
    if index >= count {
        return None;
    }
    let (offset, size) = (word(8 * index)? as usize, word(8 * index + 4)?);
    if size & 0x8000_0000 != 0 {
        let end = (index + 1..count)
            .filter_map(|i| Some((word(8 * i)? as usize, word(8 * i + 4)?)))
            .find(|(_, s)| *s != 0)
            .map(|(o, _)| o)
            .unwrap_or(archive.len());
        unlz11(archive.get(offset..end)?)
    } else {
        Some(archive.get(offset..offset + size as usize)?.to_vec())
    }
}

/// A message archive's message table.
pub(super) fn message_table(archive: &[u8], index: usize) -> Option<Vec<Vec<u16>>> {
    let block = archive_entry(archive, index)?;
    // A message table: " GSM", u16 0x100, the message count at +6, then
    // (offset, length) u16 pairs from +0xc.
    let half = |at: usize| block.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()));
    let messages = half(6)? as usize;
    (0..messages)
        .map(|i| {
            let (at, len) = (half(0xc + 4 * i)? as usize, half(0xe + 4 * i)? as usize);
            (0..len).map(|k| Some(half(at + 2 * k)? ^ 0x5555)).collect()
        })
        .collect()
}
