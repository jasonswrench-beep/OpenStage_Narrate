//! The cover picture (checklist 7.09): its format, size in pixels, colour and resolution, read from the file's own bytes (never
//! its name), and checked against the profile's cover rules. What the picture shows is for a person to look at.

use crate::profile::{CoverRules, Severity};
use crate::report::Status;

/// The picture's colour model, as far as the cover rules care.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    Rgb,
    /// RGB with transparency (or another extra channel).
    RgbAlpha,
    Cmyk,
    Grey,
    /// At most 256 colours, picked from a table.
    Palette,
    Other,
}

/// The resolution the file gives itself. It changes nothing in the picture; ACX asks for it all the same.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// Recorded by a version of this program that did not read it.
    #[default]
    NotRead,
    /// The file does not say.
    NotStated,
    /// Dots per inch, the lower of across and down.
    Dpi(f64),
}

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
    /// None in projects made before it was read: then worked out from the format and the channels.
    #[serde(default)]
    pub colour: Option<Colour>,
    #[serde(default)]
    pub resolution: Resolution,
}

impl CoverInfo {
    pub fn colour(&self) -> Colour {
        self.colour.unwrap_or(match (self.format.as_str(), self.channels) {
            ("png", 3) if self.bits == 0 => Colour::Palette,
            (_, 3) => Colour::Rgb,
            ("png", 4) => Colour::RgbAlpha,
            ("jpeg", 4) => Colour::Cmyk,
            (_, 1 | 2) => Colour::Grey,
            _ => Colour::Other,
        })
    }
}

/// What is read from a picture's bytes.
struct Read {
    width: u32,
    height: u32,
    channels: u8,
    bits: u8,
    colour: Colour,
    dpi: Option<f64>,
}

/// Dots per inch from a whole number of dots per centimetre or metre. Such a file cannot say 72 dpi exactly (28.35 a
/// centimetre), so a whole dpi that rounds, or is cut, to the number stored is taken as what was meant.
fn dpi_from_whole(n: u32, per_inch: f64) -> f64 {
    let dpi = n as f64 * per_inch;
    let whole = dpi.ceil();
    let stored = whole / per_inch;
    if stored.round() == n as f64 || stored.floor() == n as f64 {
        whole
    } else {
        dpi
    }
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}

fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// The resolution in a JFIF header (the segment after its length), if it gives one in inches or centimetres.
fn jfif_dpi(s: &[u8]) -> Option<f64> {
    if !s.starts_with(b"JFIF\0") {
        return None;
    }
    let n = be16(s, 8)?.min(be16(s, 10)?);
    match (*s.get(7)?, n) {
        (_, 0) => None,
        (1, n) => Some(n as f64),
        (2, n) => Some(dpi_from_whole(n, 2.54)),
        _ => None, // only the shape of a pixel
    }
}

fn jpeg(b: &[u8]) -> Option<Read> {
    let mut i = 2;
    let (mut jfif, mut exif) = (None, None);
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
        let segment = b.get(i + 4..i + 2 + len).unwrap_or(&[]);
        if marker == 0xE0 {
            jfif = jfif.or_else(|| jfif_dpi(segment));
        } else if marker == 0xE1 && segment.starts_with(b"Exif\0\0") {
            exif = exif.or_else(|| Tags::read(&segment[6..]).and_then(|t| t.dpi));
        }
        // Start of frame (baseline, extended, progressive, lossless...), not DHT (C4), JPG (C8) or DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let bits = *b.get(i + 4)?;
            let height = be16(b, i + 5)?;
            let width = be16(b, i + 7)?;
            let channels = *b.get(i + 9)?;
            let colour = match channels {
                1 => Colour::Grey,
                3 => Colour::Rgb,
                4 => Colour::Cmyk,
                _ => Colour::Other,
            };
            return Some(Read { width, height, channels, bits, colour, dpi: jfif.or(exif) });
        }
        i += 2 + len;
    }
    None
}

fn png(b: &[u8]) -> Option<Read> {
    if b.get(12..16)? != b"IHDR" {
        return None;
    }
    let (width, height) = (be32(b, 16)?, be32(b, 20)?);
    let depth = *b.get(24)?;
    let (channels, mut colour) = match *b.get(25)? {
        0 => (1, Colour::Grey),
        2 => (3, Colour::Rgb),
        3 => (3, Colour::Palette), // shown as RGB, but at most 8 bits a pixel
        4 => (2, Colour::Grey),
        6 => (4, Colour::RgbAlpha),
        _ => return None,
    };
    let bits = if colour == Colour::Palette { 0 } else { depth };
    // The chunks before the picture: its resolution (pHYs, a metre), and one colour marked transparent (tRNS).
    let mut dpi = None;
    let mut i = 33;
    while let (Some(len), Some(kind)) = (be32(b, i), b.get(i + 4..i + 8)) {
        match kind {
            b"IDAT" | b"IEND" => break,
            b"pHYs" if b.get(i + 16) == Some(&1) => {
                let n = be32(b, i + 8)?.min(be32(b, i + 12)?);
                dpi = (n > 0).then(|| dpi_from_whole(n, 0.0254));
            }
            b"tRNS" if colour == Colour::Rgb => colour = Colour::RgbAlpha,
            _ => {}
        }
        i += 12 + len as usize;
    }
    Some(Read { width, height, channels, bits, colour, dpi })
}

/// The tags of a TIFF file's first picture; a JPEG's Exif data is written the same way.
#[derive(Default)]
struct Tags {
    width: u32,
    height: u32,
    samples: u32,
    bits: u32,
    photometric: Option<u32>,
    dpi: Option<f64>,
}

impl Tags {
    fn read(b: &[u8]) -> Option<Tags> {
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
        let ratio_at = |i: usize| -> Option<f64> {
            let (n, d) = (u32_at(i)?, u32_at(i + 4)?);
            (n > 0 && d > 0).then(|| n as f64 / d as f64)
        };
        let ifd = u32_at(4)? as usize;
        let n = u16_at(ifd)? as usize;
        let mut t = Tags { samples: 1, bits: 1, ..Tags::default() };
        // Inches unless the file says otherwise.
        let (mut across, mut down, mut unit) = (None, None, 2);
        for k in 0..n {
            let e = ifd + 2 + k * 12;
            let (tag, kind) = (u16_at(e)?, u16_at(e + 2)?);
            let value = if kind == 3 { u16_at(e + 8)? } else { u32_at(e + 8)? };
            match tag {
                256 => t.width = value,
                257 => t.height = value,
                // Up to two 16-bit numbers fit in the tag itself; more are kept elsewhere.
                258 => t.bits = if u32_at(e + 4)? > 2 { u16_at(u32_at(e + 8)? as usize)? } else { value },
                262 => t.photometric = Some(value),
                277 => t.samples = value,
                282 => across = ratio_at(value as usize),
                283 => down = ratio_at(value as usize),
                296 => unit = value,
                _ => {}
            }
        }
        let lower = match (across, down) {
            (Some(a), Some(d)) => Some(f64::min(a, d)),
            (a, d) => a.or(d),
        };
        t.dpi = match unit {
            2 => lower,
            3 => lower.map(|x| if x.fract() == 0.0 { dpi_from_whole(x as u32, 2.54) } else { x * 2.54 }),
            _ => None,
        };
        Some(t)
    }
}

fn tiff(b: &[u8]) -> Option<Read> {
    let t = Tags::read(b)?;
    let colour = match (t.photometric, t.samples) {
        (Some(5), _) => Colour::Cmyk,
        (Some(0 | 1), _) => Colour::Grey,
        (Some(3), _) => Colour::Palette,
        // 2 is RGB; 6 is RGB stored as a JPEG stores it.
        (Some(2 | 6) | None, 3) => Colour::Rgb,
        (Some(2 | 6), 4..) => Colour::RgbAlpha,
        (None, 1 | 2) => Colour::Grey,
        _ => Colour::Other,
    };
    Some(Read { width: t.width, height: t.height, channels: t.samples as u8, bits: t.bits as u8, colour, dpi: t.dpi })
}

/// Reads a picture's format, size, colour and resolution from its bytes; None if it is none of JPEG, PNG or TIFF.
pub fn inspect(b: &[u8]) -> Option<CoverInfo> {
    let (format, r) = if b.starts_with(&[0xFF, 0xD8]) {
        ("jpeg", jpeg(b)?)
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("png", png(b)?)
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        ("tiff", tiff(b)?)
    } else {
        return None;
    };
    Some(CoverInfo {
        format: format.into(),
        width: r.width,
        height: r.height,
        channels: r.channels,
        bits: r.bits,
        bytes: b.len() as u64,
        colour: Some(r.colour),
        resolution: r.dpi.map_or(Resolution::NotStated, Resolution::Dpi),
    })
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
    let finding = |out: &mut Vec<CoverFinding>, ok: bool, good: String, wrong: String| out.push(if ok { CoverFinding { status: Status::Pass, words: good } } else { CoverFinding { status: bad, words: format!("{wrong}{unconfirmed}") } });
    let Some(c) = info else {
        return vec![CoverFinding { status: bad, words: format!("the cover is not a JPEG, PNG or TIFF picture this program can read{unconfirmed}") }];
    };
    finding(&mut out, rules.formats.contains(&c.format), format!("format {}", c.format.to_uppercase()), format!("format {}, not one of {}", c.format.to_uppercase(), rules.formats.join(", ").to_uppercase()));
    finding(&mut out, !rules.square || c.width == c.height, format!("square, {} × {} pixels", c.width, c.height), format!("{} × {} pixels is not square", c.width, c.height));
    finding(&mut out, c.width.min(c.height) >= rules.min_pixels, format!("at least {0} × {0} pixels", rules.min_pixels), format!("{} × {} pixels is smaller than {2} × {2}", c.width, c.height, rules.min_pixels));
    let colour = c.colour();
    if rules.rgb_24bit && colour == Colour::RgbAlpha && c.bits >= 8 {
        out.push(CoverFinding { status: Status::Warning, words: "RGB colour with transparency, which the requirements do not mention: save the picture without it to be safe".into() });
    } else if rules.rgb_24bit {
        let wrong = match colour {
            Colour::Rgb | Colour::RgbAlpha => format!("RGB colour with {} bits for each of red, green and blue", c.bits),
            Colour::Cmyk => "CMYK colour, made for printing".into(),
            Colour::Grey => "greyscale".into(),
            Colour::Palette => "a table of at most 256 colours".into(),
            Colour::Other => "a kind of colour this program does not know".into(),
        };
        let ok = colour == Colour::Rgb && c.bits >= 8;
        finding(&mut out, ok, format!("{}-bit RGB colour", 3 * c.bits as u32), format!("{wrong}, not RGB of at least 24 bits (8 each of red, green and blue)"));
    }
    if let Some(min) = rules.min_dpi {
        let warn = |words: String| CoverFinding { status: Status::Warning, words };
        match c.resolution {
            Resolution::Dpi(d) => {
                let shown = (d * 100.0).floor() / 100.0;
                finding(&mut out, d >= min as f64, format!("{shown} dpi"), format!("{shown} dpi is under {min} dpi: set the resolution where the picture was made (its pixels stay as they are)"));
            }
            Resolution::NotStated => out.push(warn(format!("the file does not say its resolution; at least {min} dpi is asked for"))),
            Resolution::NotRead => out.push(warn(format!("this picture was added before its resolution was checked (at least {min} dpi): choose it again to check it"))),
        }
    }
    let mb = c.bytes as f64 / 1_000_000.0;
    finding(&mut out, mb <= rules.max_megabytes, format!("{mb:.1} MB"), format!("{mb:.1} MB is over {} MB", rules.max_megabytes));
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
        jpeg_with(w, h, channels, &jfif(1, 72))
    }

    /// A JFIF header giving a resolution: unit 1 is inches, 2 centimetres, 0 none.
    fn jfif(unit: u8, n: u16) -> Vec<u8> {
        let mut b = b"\xFF\xE0\x00\x10JFIF\0\x01\x02".to_vec();
        b.push(unit);
        b.extend(n.to_be_bytes());
        b.extend(n.to_be_bytes());
        b.extend([0, 0]);
        b
    }

    fn jpeg_with(w: u16, h: u16, channels: u8, segments: &[u8]) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8];
        b.extend(segments);
        b.extend([0xFF, 0xC0, 0x00, 8 + 3 * channels, 8]);
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.push(channels);
        b.extend(vec![0; 3 * channels as usize]);
        b
    }

    fn png_bytes(w: u32, h: u32, color: u8) -> Vec<u8> {
        png_with(w, h, color, 8, &[(b"pHYs", &phys(2835))])
    }

    fn phys(per_metre: u32) -> Vec<u8> {
        [&per_metre.to_be_bytes()[..], &per_metre.to_be_bytes(), &[1]].concat()
    }

    fn png_with(w: u32, h: u32, color: u8, depth: u8, chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([depth, color, 0, 0, 0, 0, 0, 0, 0]);
        for (kind, data) in chunks {
            b.extend((data.len() as u32).to_be_bytes());
            b.extend(*kind);
            b.extend(*data);
            b.extend([0; 4]);
        }
        b
    }

    /// A little-endian TIFF (or, after "Exif\0\0", a JPEG's Exif data): its tags, then the resolution they point to.
    fn tiff_bytes(photometric: u16, samples: u16, bits: u16, unit: u16, per_unit: (u32, u32)) -> Vec<u8> {
        let after = 8 + 2 + 9 * 12 + 4;
        let mut b = b"II*\0\x08\0\0\0\x09\0".to_vec();
        let mut tag = |t: u16, kind: u16, count: u32, value: u32| {
            b.extend(t.to_le_bytes());
            b.extend(kind.to_le_bytes());
            b.extend(count.to_le_bytes());
            b.extend(value.to_le_bytes());
        };
        tag(256, 4, 1, 2400);
        tag(257, 4, 1, 2400);
        // One or two sizes fit in the tag; more are kept after the resolution.
        tag(258, 3, samples as u32, if samples > 2 { after + 8 } else { bits as u32 * 0x1_0001 });
        tag(262, 3, 1, photometric as u32);
        tag(277, 3, 1, samples as u32);
        tag(282, 5, 1, after);
        tag(283, 5, 1, after);
        tag(296, 3, 1, unit as u32);
        tag(305, 4, 1, 0);
        b.extend([0; 4]);
        b.extend(per_unit.0.to_le_bytes());
        b.extend(per_unit.1.to_le_bytes());
        for _ in 0..samples {
            b.extend(bits.to_le_bytes());
        }
        b
    }

    fn only(b: &[u8], status: Status) -> Vec<String> {
        check(inspect(b).as_ref(), &Profile::acx().cover.unwrap()).into_iter().filter(|f| f.status == status).map(|f| f.words).collect()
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
        // Not square and too small; CMYK. The page has been read, so these fail and nothing is said of its source.
        assert_eq!(only(&jpeg_bytes(1600, 2400, 3), Status::Fail).len(), 2);
        let cmyk = only(&jpeg_bytes(2400, 2400, 4), Status::Fail);
        assert!(cmyk.len() == 1 && cmyk[0].contains("CMYK") && !cmyk[0].contains("not yet confirmed"), "{cmyk:?}");
        let rules = Profile::acx().cover.unwrap();
        assert_eq!(only(&jpeg_bytes(2400, 2400, 3), Status::ReviewRequired).len(), rules.look.len());
        let unreadable = check(None, &rules);
        assert!(unreadable[0].status == Status::Fail && unreadable[0].words.contains("not a JPEG, PNG or TIFF"));
    }

    #[test]
    fn colour_of_24_bits_or_more_passes_and_transparency_is_a_warning() {
        let clean = |b: &[u8]| statuses(b).iter().all(|s| *s == Status::Pass);
        let deep = png_with(2400, 2400, 2, 16, &[(b"pHYs", &phys(2835))]);
        assert!(clean(&deep) && only(&deep, Status::Pass).contains(&"48-bit RGB colour".to_string()));
        assert!(clean(&tiff_bytes(2, 3, 8, 2, (300, 1))) && clean(&tiff_bytes(2, 3, 16, 2, (300, 1))) && clean(&tiff_bytes(6, 3, 8, 2, (300, 1))));
        // Transparency: a channel of its own, or one colour marked transparent.
        for b in [png_bytes(2400, 2400, 6), png_with(2400, 2400, 2, 8, &[(b"pHYs", &phys(2835)), (b"tRNS", &[0; 6])]), tiff_bytes(2, 4, 8, 2, (300, 1))] {
            let w = only(&b, Status::Warning);
            assert!(w.len() == 1 && w[0].contains("transparency") && only(&b, Status::Fail).is_empty(), "{w:?}");
        }
        // CMYK, grey (with and without transparency) and a colour table are not 24-bit RGB.
        for (b, word) in [(tiff_bytes(5, 4, 8, 2, (300, 1)), "CMYK"), (tiff_bytes(1, 2, 8, 2, (300, 1)), "greyscale"), (png_bytes(2400, 2400, 0), "greyscale"), (png_bytes(2400, 2400, 4), "greyscale"), (png_bytes(2400, 2400, 3), "256 colours")] {
            let f = only(&b, Status::Fail);
            assert!(f.len() == 1 && f[0].contains(word), "{f:?}");
        }
        assert_eq!(inspect(&tiff_bytes(1, 2, 8, 2, (300, 1))).unwrap().bits, 8);
    }

    #[test]
    fn resolution_is_read_wherever_a_file_keeps_it() {
        let dpi = |b: &[u8]| inspect(b).unwrap().resolution;
        let j = |s: &[u8]| jpeg_with(2400, 2400, 3, s);
        assert_eq!(dpi(&j(&jfif(1, 300))), Resolution::Dpi(300.0));
        // 72 dpi is 28.35 a centimetre and 2834.6 a metre: rounded or cut to a whole number, it is still 72.
        assert_eq!(dpi(&j(&jfif(2, 28))), Resolution::Dpi(72.0));
        for n in [2834, 2835] {
            let Resolution::Dpi(d) = dpi(&png_with(2400, 2400, 2, 8, &[(b"pHYs", &phys(n))])) else { panic!() };
            assert!((72.0..72.02).contains(&d), "{n}: {d}");
        }
        assert_eq!(dpi(&tiff_bytes(2, 3, 8, 3, (28, 1))), Resolution::Dpi(72.0));
        // In Exif, when the JFIF header gives only the shape of a pixel.
        let data = [b"Exif\0\0".to_vec(), tiff_bytes(2, 3, 8, 2, (720_000, 10_000))].concat();
        let exif = [&[0xFF, 0xE1][..], &(data.len() as u16 + 2).to_be_bytes(), &data].concat();
        assert_eq!(dpi(&j(&[jfif(0, 1), exif].concat())), Resolution::Dpi(72.0));

        // Not said: a warning. Too low: a failure.
        for b in [j(&jfif(0, 1)), j(&[]), png_with(2400, 2400, 2, 8, &[]), tiff_bytes(2, 3, 8, 1, (1, 1))] {
            assert_eq!(dpi(&b), Resolution::NotStated);
            assert!(only(&b, Status::Warning)[0].contains("does not say its resolution") && only(&b, Status::Fail).is_empty());
        }
        for b in [j(&jfif(1, 71)), j(&jfif(2, 27)), png_with(2400, 2400, 2, 8, &[(b"pHYs", &phys(2800))]), tiff_bytes(2, 3, 8, 2, (7199, 100))] {
            assert!(only(&b, Status::Fail)[0].contains("under 72 dpi"));
        }
    }

    #[test]
    fn a_cover_recorded_before_resolution_was_read_still_opens() {
        let old: CoverInfo = serde_json::from_str(r#"{"format":"png","width":2400,"height":2400,"channels":4,"bits":8,"bytes":1000}"#).unwrap();
        assert_eq!((old.colour(), old.resolution), (Colour::RgbAlpha, Resolution::NotRead));
        let f = check(Some(&old), &Profile::acx().cover.unwrap());
        assert!(f.iter().any(|f| f.status == Status::Warning && f.words.contains("choose it again")));
        assert!(f.iter().all(|f| f.status != Status::Fail));
    }

    #[test]
    fn damaged_headers_never_stop_the_program() {
        for whole in [jpeg_bytes(2400, 2400, 3), png_bytes(2400, 2400, 2), tiff_bytes(2, 3, 8, 2, (300, 1))] {
            for n in 0..whole.len() {
                let _ = inspect(&whole[..n]);
                let mut b = whole.clone();
                b[n] = 0xFF;
                let _ = inspect(&b);
            }
        }
    }
}
