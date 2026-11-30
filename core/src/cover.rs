//! The cover picture (checklist 7.09): its format, size in pixels and colour, read from the file's own bytes (never
//! its name), and checked against the profile's cover rules. What the picture shows is for a person to look at.

use crate::profile::{CoverRules, Severity};
use crate::report::Status;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CoverInfo {
    /// "jpeg", "png" or "tiff".
    pub format: String,
    pub width: u32,
    pub height: u32,
    /// Colour channels and bits per channel ("3 × 8 bits"); CMYK pictures have 4 channels.
    pub channels: u8,
    pub bits: u8,
    pub bytes: u64,
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}

fn jpeg(b: &[u8]) -> Option<(u32, u32, u8, u8)> {
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let len = be16(b, i + 2)? as usize;
        // Start of frame (baseline, extended, progressive, lossless...), not DHT (C4), JPG (C8) or DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let bits = *b.get(i + 4)?;
            let height = be16(b, i + 5)?;
            let width = be16(b, i + 7)?;
            let channels = *b.get(i + 9)?;
            return Some((width, height, channels, bits));
        }
        i += 2 + len;
    }
    None
}

fn png(b: &[u8]) -> Option<(u32, u32, u8, u8)> {
    if b.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
    let depth = *b.get(24)?;
    let channels = match *b.get(25)? {
        0 => 1, // greyscale
        2 => 3, // RGB
        3 => 3, // palette: shown as RGB, but at most 8 bits a pixel
        4 => 2, // greyscale with alpha
        6 => 4, // RGB with alpha
        _ => return None,
    };
    let depth = if b[25] == 3 { 0 } else { depth };
    Some((w, h, channels, depth))
}

fn tiff(b: &[u8]) -> Option<(u32, u32, u8, u8)> {
    let le = match b.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |i: usize| -> Option<u32> {
        let x = [*b.get(i)?, *b.get(i + 1)?];
        Some(if le { u16::from_le_bytes(x) } else { u16::from_be_bytes(x) } as u32)
    };
    let u32_at = |i: usize| -> Option<u32> {
        let x: [u8; 4] = b.get(i..i + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) })
    };
    let ifd = u32_at(4)? as usize;
    let n = u16_at(ifd)? as usize;
    let (mut w, mut h, mut spp, mut bits) = (0, 0, 1, 1);
    for k in 0..n {
        let e = ifd + 2 + k * 12;
        let (tag, kind) = (u16_at(e)?, u16_at(e + 2)?);
        let value = if kind == 3 { u16_at(e + 8)? } else { u32_at(e + 8)? };
        match tag {
            256 => w = value,
            257 => h = value,
            258 => bits = if u32_at(e + 4)? > 1 { u16_at(u32_at(e + 8)? as usize)? } else { value },
            277 => spp = value,
            _ => {}
        }
    }
    Some((w, h, spp as u8, bits as u8))
}

/// Reads a picture's format, size and colour from its bytes; None if it is none of JPEG, PNG or TIFF.
pub fn inspect(b: &[u8]) -> Option<CoverInfo> {
    let (format, (width, height, channels, bits)) = if b.starts_with(&[0xFF, 0xD8]) {
        ("jpeg", jpeg(b)?)
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("png", png(b)?)
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        ("tiff", tiff(b)?)
    } else {
        return None;
    };
    Some(CoverInfo { format: format.into(), width, height, channels, bits, bytes: b.len() as u64 })
}

/// One finding about the cover, in words.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CoverFinding {
    pub status: Status,
    pub words: String,
}

/// The cover against the rules: what was measured, and what a person must look at (always review required).
pub fn check(info: Option<&CoverInfo>, rules: &CoverRules) -> Vec<CoverFinding> {
    let bad = match rules.severity {
        Severity::Fail => Status::Fail,
        Severity::Warning => Status::Warning,
    };
    let unconfirmed = if rules.source.verified.is_none() { " (the requirement's source is not yet confirmed, so this is a warning)" } else { "" };
    let mut out = Vec::new();
    let mut put = |ok: bool, good: String, wrong: String| out.push(if ok { CoverFinding { status: Status::Pass, words: good } } else { CoverFinding { status: bad, words: format!("{wrong}{unconfirmed}") } });
    let Some(c) = info else {
        return vec![CoverFinding { status: bad, words: format!("the cover is not a JPEG, PNG or TIFF picture this program can read{unconfirmed}") }];
    };
    put(rules.formats.contains(&c.format), format!("format {}", c.format.to_uppercase()), format!("format {}, not one of {}", c.format.to_uppercase(), rules.formats.join(", ").to_uppercase()));
    put(!rules.square || c.width == c.height, format!("square, {} × {} pixels", c.width, c.height), format!("{} × {} pixels is not square", c.width, c.height));
    put(c.width.min(c.height) >= rules.min_pixels, format!("at least {0} × {0} pixels", rules.min_pixels), format!("{} × {} pixels is smaller than {2} × {2}", c.width, c.height, rules.min_pixels));
    put(!rules.rgb_24bit || (c.channels == 3 && c.bits == 8), "24-bit RGB colour".into(), format!("{} channel(s) of {} bits, not 24-bit RGB (8 bits each of red, green and blue){}", c.channels, c.bits, if c.channels == 4 && c.format == "jpeg" { ": this looks like CMYK" } else { "" }));
    let mb = c.bytes as f64 / 1_000_000.0;
    put(mb <= rules.max_megabytes, format!("{mb:.1} MB"), format!("{mb:.1} MB is over {} MB", rules.max_megabytes));
    for l in &rules.look {
        out.push(CoverFinding { status: Status::ReviewRequired, words: format!("look: {l}") });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;

    /// A minimal JPEG header with a baseline frame.
    fn jpeg_bytes(w: u16, h: u16, channels: u8) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xC0, 0x00, 8 + 3 * channels as u8, 8];
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.push(channels);
        b.extend(vec![0; 3 * channels as usize]);
        b
    }

    fn png_bytes(w: u32, h: u32, color: u8) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, color, 0, 0, 0]);
        b
    }

    fn statuses(b: &[u8]) -> Vec<Status> {
        let rules = Profile::acx().cover.unwrap();
        check(inspect(b).as_ref(), &rules).into_iter().filter(|f| f.status != Status::ReviewRequired).map(|f| f.status).collect()
    }

    #[test]
    fn sizes_and_colour_are_read_from_the_bytes() {
        let j = inspect(&jpeg_bytes(3000, 3000, 3)).unwrap();
        assert_eq!((j.format.as_str(), j.width, j.height, j.channels, j.bits), ("jpeg", 3000, 3000, 3, 8));
        let p = inspect(&png_bytes(2400, 2400, 6)).unwrap();
        assert_eq!((p.format.as_str(), p.channels), ("png", 4));
        assert!(inspect(b"GIF89a....").is_none());
    }

    #[test]
    fn the_rules_are_applied_and_the_look_is_left_to_a_person() {
        assert!(statuses(&jpeg_bytes(2400, 2400, 3)).iter().all(|s| *s == Status::Pass));
        // Not square and too small; CMYK; RGBA PNG.
        assert_eq!(statuses(&jpeg_bytes(1600, 2400, 3)).iter().filter(|s| **s == Status::Warning).count(), 2);
        assert_eq!(statuses(&jpeg_bytes(2400, 2400, 4)).iter().filter(|s| **s == Status::Warning).count(), 1);
        assert_eq!(statuses(&png_bytes(2400, 2400, 6)).iter().filter(|s| **s == Status::Warning).count(), 1);
        let rules = Profile::acx().cover.unwrap();
        let all = check(inspect(&jpeg_bytes(2400, 2400, 3)).as_ref(), &rules);
        assert_eq!(all.iter().filter(|f| f.status == Status::ReviewRequired).count(), 3);
        assert!(check(None, &rules)[0].words.contains("not a JPEG, PNG or TIFF"));
    }
}
