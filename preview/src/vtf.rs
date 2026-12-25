//! `.vtf` (Valve Texture Format 7.0–7.5): первый кадр, все мипы от большего к меньшему.
//! DXT отдаются как есть (GPU распакует сам), несжатые форматы переводятся в RGBA8.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Dxt1,
    Dxt3,
    Dxt5,
    Rgba8,
}

pub struct Mip {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub struct Texture {
    pub format: Format,
    /// mips[0] — полный размер.
    pub mips: Vec<Mip>,
}

// Коды форматов VTF (IMAGE_FORMAT_*).
const RGBA8888: i32 = 0;
const ABGR8888: i32 = 1;
const RGB888: i32 = 2;
const BGR888: i32 = 3;
const I8: i32 = 5;
const IA88: i32 = 6;
const BGRA8888: i32 = 12;
const DXT1: i32 = 13;
const DXT3: i32 = 14;
const DXT5: i32 = 15;
const BGRX8888: i32 = 16;
const DXT1_ONEBITALPHA: i32 = 20;

fn size(fmt: i32, w: u32, h: u32) -> Option<usize> {
    let blocks = (w.div_ceil(4) * h.div_ceil(4)) as usize;
    let px = (w * h) as usize;
    Some(match fmt {
        DXT1 | DXT1_ONEBITALPHA => blocks * 8,
        DXT3 | DXT5 => blocks * 16,
        RGBA8888 | ABGR8888 | BGRA8888 | BGRX8888 => px * 4,
        RGB888 | BGR888 => px * 3,
        IA88 => px * 2,
        I8 => px,
        _ => return None,
    })
}

fn to_rgba(fmt: i32, d: &[u8]) -> Vec<u8> {
    let bpp = match fmt {
        RGB888 | BGR888 => 3,
        IA88 => 2,
        I8 => 1,
        _ => 4,
    };
    d.chunks_exact(bpp)
        .flat_map(|p| match fmt {
            RGBA8888 => [p[0], p[1], p[2], p[3]],
            ABGR8888 => [p[3], p[2], p[1], p[0]],
            BGRA8888 => [p[2], p[1], p[0], p[3]],
            BGRX8888 => [p[2], p[1], p[0], 255],
            RGB888 => [p[0], p[1], p[2], 255],
            BGR888 => [p[2], p[1], p[0], 255],
            IA88 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[0], p[0], 255],
        })
        .collect()
}

/// Анимационный лист спрайтов (ресурс VTF 7.3+ с тегом `0x10`): последовательности → кадры (u0, v0, u1, v1).
/// Формат: версия, число последовательностей; у каждой — номер, clamp, число кадров, длительность;
/// кадр — длительность и 1 (версия 0) или 4 прямоугольника; берём первый.
pub fn sheet(d: &[u8]) -> Vec<Vec<[f32; 4]>> {
    let u32_at = |o: usize| {
        d.get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let f32_at = |o: usize| u32_at(o).map(f32::from_bits);
    if d.get(..4) != Some(b"VTF\0") || u32_at(8).is_none_or(|m| m < 3) {
        return Vec::new();
    }
    let n = u32_at(68).unwrap_or(0) as usize;
    let Some(off) = (0..n.min(32)).find_map(|i| {
        (d.get(80 + i * 8..80 + i * 8 + 3) == Some(&[0x10, 0, 0][..]))
            .then(|| u32_at(80 + i * 8 + 4))
            .flatten()
    }) else {
        return Vec::new();
    };
    let mut p = off as usize + 4; // размер блока
    let (Some(version), Some(count)) = (u32_at(p), u32_at(p + 4)) else {
        return Vec::new();
    };
    let images = if version == 0 { 1 } else { 4 };
    p += 8;
    let mut out = Vec::new();
    for _ in 0..count.min(64) {
        let Some(frames) = u32_at(p + 8) else { break };
        p += 16;
        let mut seq = Vec::new();
        for _ in 0..frames.min(1024) {
            let rect = [f32_at(p + 4), f32_at(p + 8), f32_at(p + 12), f32_at(p + 16)];
            let Some(rect) = rect.into_iter().collect::<Option<Vec<f32>>>() else {
                return out;
            };
            seq.push([rect[0], rect[1], rect[2], rect[3]]);
            p += 4 + 16 * images;
        }
        out.push(seq);
    }
    out
}

pub fn parse(d: &[u8]) -> Result<Texture, String> {
    let u16_at = |o: usize| {
        d.get(o..o + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or("короткий заголовок")
    };
    let u32_at = |o: usize| {
        d.get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .ok_or("короткий заголовок")
    };
    if d.get(..4) != Some(b"VTF\0") {
        return Err("не VTF".into());
    }
    let minor = u32_at(8)?;
    let header = u32_at(12)? as usize;
    let (w, h) = (u16_at(16)? as u32, u16_at(18)? as u32);
    let flags = u32_at(20)?;
    let frames = u16_at(24)?.max(1) as usize;
    let fmt = u32_at(52)? as i32;
    let mip_count = *d.get(56).ok_or("короткий заголовок")? as usize;
    let low_fmt = u32_at(57)? as i32;
    let (lw, lh) = (
        *d.get(61).ok_or("короткий заголовок")? as u32,
        *d.get(62).ok_or("короткий заголовок")? as u32,
    );
    let depth = if minor >= 2 {
        u16_at(63)?.max(1) as usize
    } else {
        1
    };
    let faces = if flags & 0x4000 != 0 { 6 } else { 1 }; // ENVMAP
    if size(fmt, 1, 1).is_none() {
        return Err(format!("формат VTF {fmt} не поддержан"));
    }

    let mut data_start = header
        + if low_fmt >= 0 {
            size(low_fmt, lw, lh).unwrap_or(0)
        } else {
            0
        };
    if minor >= 3 {
        let n = u32_at(68)? as usize;
        data_start = (0..n)
            .find_map(|i| {
                (d.get(80 + i * 8..80 + i * 8 + 3) == Some(&[0x30, 0, 0][..]))
                    .then(|| u32_at(80 + i * 8 + 4))
            })
            .ok_or("нет ресурса high-res")?? as usize;
    }

    // В файле мипы идут от меньшего к большему; в каждом мипе — кадры × грани × срезы.
    let dims = |m: usize| ((w >> m).max(1), (h >> m).max(1));
    let mut off = data_start;
    let mut mips = Vec::with_capacity(mip_count);
    for m in (0..mip_count.max(1)).rev() {
        let (mw, mh) = dims(m);
        let one = size(fmt, mw, mh).unwrap() * ((depth >> m).max(1));
        let raw = d.get(off..off + one).ok_or("данные мипа обрезаны")?;
        mips.push(Mip {
            width: mw,
            height: mh,
            data: if matches!(fmt, DXT1 | DXT1_ONEBITALPHA | DXT3 | DXT5) {
                raw.to_vec()
            } else {
                to_rgba(fmt, raw)
            },
        });
        off += one * frames * faces;
    }
    mips.reverse();
    let format = match fmt {
        DXT1 | DXT1_ONEBITALPHA => Format::Dxt1,
        DXT3 => Format::Dxt3,
        DXT5 => Format::Dxt5,
        _ => Format::Rgba8,
    };
    Ok(Texture { format, mips })
}

