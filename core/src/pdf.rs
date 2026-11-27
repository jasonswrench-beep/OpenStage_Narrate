//! The report as a tagged PDF (checklist 2.04), written directly: no PDF library, nothing downloaded.
//!
//! Accessibility: the document is marked as tagged, with a structure tree (Document, H1, H2, H3, P) in reading order,
//! a title shown in the window bar, and its language. Page numbers are marked as artifacts so screen readers skip
//! them. Text uses the standard Helvetica fonts (not embedded), which keeps the file small; that falls short of full
//! PDF/UA, which requires embedded fonts. Characters outside Windows-1252 are replaced with "?".

use crate::check::format_duration;
use crate::report::{finding_sentence, Finding, Purpose, Report, Status};
use std::fmt::Write;

const PAGE_W: f64 = 612.0; // US Letter
const PAGE_H: f64 = 792.0;
const MARGIN: f64 = 54.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    H1,
    H2,
    H3,
    P,
    Small,
}

impl Kind {
    fn size(self) -> f64 {
        match self {
            Kind::H1 => 18.0,
            Kind::H2 => 14.0,
            Kind::H3 => 11.5,
            Kind::P => 10.0,
            Kind::Small => 8.5,
        }
    }
    fn bold(self) -> bool {
        matches!(self, Kind::H1 | Kind::H2 | Kind::H3)
    }
    fn tag(self) -> &'static str {
        match self {
            Kind::H1 => "H1",
            Kind::H2 => "H2",
            Kind::H3 => "H3",
            Kind::P | Kind::Small => "P",
        }
    }
    fn space_before(self) -> f64 {
        match self {
            Kind::H1 => 0.0,
            Kind::H2 => 14.0,
            Kind::H3 => 9.0,
            Kind::P | Kind::Small => 3.0,
        }
    }
}

struct Block {
    kind: Kind,
    text: String,
}

/// Helvetica and Helvetica-Bold advance widths (1/1000 em) for ASCII 32..126, from the standard font metrics.
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584,
    584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611,
    278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722,
    500, 500, 500, 334, 260, 334, 584,
];
const HELV_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584,
    584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611,
    333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778,
    556, 556, 500, 389, 280, 389, 584,
];

/// The Windows-1252 byte for a character (what the fonts are encoded in), or '?' when it has none.
fn win1252(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{2212}' => b'-',
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2026}' => 0x85,
        '\u{2022}' => 0x95,
        '\u{00A0}'..='\u{00FF}' => c as u32 as u8,
        _ => b'?',
    }
}

fn width(text: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &HELV_BOLD } else { &HELV };
    let units: u32 = text
        .chars()
        .map(|c| {
            let b = win1252(c);
            if (32..=126).contains(&b) { table[(b - 32) as usize] as u32 } else { 556 }
        })
        .sum();
    units as f64 * size / 1000.0
}

fn wrap(text: &str, size: f64, bold: bool, max: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if width(&candidate, size, bold) <= max || line.is_empty() {
            line = candidate;
        } else {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

fn pdf_string(text: &str) -> String {
    let mut s = String::from("(");
    for c in text.chars() {
        let b = win1252(c);
        match b {
            b'(' | b')' | b'\\' => {
                s.push('\\');
                s.push(b as char);
            }
            32..=126 => s.push(b as char),
            _ => {
                let _ = write!(s, "\\{b:03o}");
            }
        }
    }
    s.push(')');
    s
}

/// A PDF text string for metadata: plain when ASCII, UTF-16 otherwise.
fn text_string(text: &str) -> String {
    if text.is_ascii() {
        return pdf_string(text);
    }
    let mut s = String::from("<FEFF");
    for u in text.encode_utf16() {
        let _ = write!(s, "{u:04X}");
    }
    s.push('>');
    s
}

fn blocks(r: &Report) -> Vec<Block> {
    let mut b = Vec::new();
    let mut add = |kind, text: String| b.push(Block { kind, text });
    add(Kind::H1, "ACX check report".into());
    add(Kind::P, r.summary.verdict.words().to_string());
    add(
        Kind::P,
        format!(
            "{} failed, {} need review, {} warnings, {} passed, {} not applicable.",
            r.summary.fail, r.summary.review_required, r.summary.warning, r.summary.pass, r.summary.not_applicable
        ),
    );

    add(Kind::H2, "About this check".into());
    add(Kind::P, format!("Profile: {} (profile id {}, version {}).", r.profile_name, r.profile_id, r.profile_version));
    add(Kind::P, format!("Measurement version: {}. Program: {} {}.", r.measurement_version, r.tool, r.engine_version));
    let scope = match r.purpose {
        Purpose::Delivery => "files to upload to ACX",
        Purpose::Master => "lossless masters (levels only; the MP3s made from them must be checked too)",
        Purpose::ByFile => "each file on its own: WAVs as masters, MP3s as files to upload",
    };
    add(Kind::P, format!("Checked as {scope}. {}", if r.package { "Roles and order came from a package list." } else { "No package list: the files were checked as single files." }));
    if let Some(t) = &r.checked_at {
        add(Kind::P, format!("Checked at {t} (UTC)."));
    }
    add(Kind::P, format!("{} file(s) checked.", r.files.len()));

    add(Kind::H2, "Files".into());
    for f in &r.files {
        add(Kind::H3, f.file.clone());
        let mut facts = vec![f.contents.clone()];
        if let Some(sr) = f.sample_rate {
            facts.push(format!("{sr} Hz"));
        }
        if let Some(c) = f.channels {
            facts.push(match c {
                1 => "mono".into(),
                2 => "stereo".into(),
                n => format!("{n} channels"),
            });
        }
        if let Some(d) = f.duration_seconds {
            facts.push(format_duration(d));
        }
        facts.push(format!("{} bytes", f.file_bytes));
        if let Some(role) = &f.role {
            facts.push(format!("role: {role}"));
        }
        facts.push(format!(
            "checked as {}",
            match f.checked_as {
                Purpose::Master => "a master",
                _ => "a file to upload",
            }
        ));
        add(Kind::P, facts.join(", ") + ".");
        if !f.file_sha256.is_empty() {
            add(Kind::Small, format!("SHA-256 fingerprint: {}", f.file_sha256));
        }
        add_findings(&mut add, &f.findings);
    }

    add(Kind::H2, "The book as a whole".into());
    add_findings(&mut add, &r.book);

    let review: Vec<&Finding> = r.all_findings().filter(|x| x.status == Status::ReviewRequired).collect();
    add(Kind::H2, "Checks that need a person".into());
    if review.is_empty() {
        add(Kind::P, "None.".into());
    }
    for x in review {
        let whose = x.file.as_deref().map(|f| format!("{f}: ")).unwrap_or_default();
        add(Kind::P, format!("{whose}{}", finding_sentence(x)));
    }
    add(
        Kind::Small,
        "Machine checks measure the files; they cannot hear editing errors, mouth noise or a misread line. A result of \"review required\" is never a pass."
            .into(),
    );
    b
}

fn add_findings(add: &mut impl FnMut(Kind, String), findings: &[Finding]) {
    // Problems first, then passes, then what did not apply.
    let mut sorted: Vec<&Finding> = findings.iter().collect();
    sorted.sort_by_key(|x| x.status);
    for x in sorted {
        let kind = if x.status == Status::NotApplicable { Kind::Small } else { Kind::P };
        let text = match (x.status, &x.note) {
            (Status::NotApplicable, Some(n)) => format!("Not applicable: {}. ({n})", x.rule_title),
            _ => finding_sentence(x),
        };
        add(kind, text);
    }
}

struct Line {
    kind: Kind,
    text: String,
    x: f64,
    y: f64,
    block: usize,
}

/// Renders the report as PDF bytes.
pub fn report_pdf(r: &Report) -> Vec<u8> {
    let blocks = blocks(r);
    let max_w = PAGE_W - 2.0 * MARGIN;
    // Lay out: lines per page.
    let mut pages: Vec<Vec<Line>> = vec![Vec::new()];
    let mut y = PAGE_H - MARGIN;
    for (bi, b) in blocks.iter().enumerate() {
        let size = b.kind.size();
        let lead = size * 1.3;
        y -= b.kind.space_before();
        let lines = wrap(&b.text, size, b.kind.bold(), max_w);
        // Keep a heading with the first lines after it.
        let need = if b.kind.bold() { lead * 3.0 } else { lead };
        if y - need < MARGIN + 20.0 && !pages.last().unwrap().is_empty() {
            pages.push(Vec::new());
            y = PAGE_H - MARGIN;
        }
        for l in lines {
            if y - lead < MARGIN + 20.0 {
                pages.push(Vec::new());
                y = PAGE_H - MARGIN;
            }
            y -= lead;
            pages.last_mut().unwrap().push(Line { kind: b.kind, text: l, x: MARGIN, y, block: bi });
        }
    }

    let n_pages = pages.len();
    // Object numbers: 1 catalog, 2 pages, 3 font, 4 bold font, 5 struct tree root, 6 Document element,
    // 7 parent tree, 8 info, then a page and its content stream for each page, then one element per block.
    let page_obj = |p: usize| 9 + 2 * p;
    let content_obj = |p: usize| 10 + 2 * p;
    let elem_obj = |b: usize| 9 + 2 * n_pages + b;

    let mut objects: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut block_mcrs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); blocks.len()];
    let mut parent_nums = String::new();
    for (p, lines) in pages.iter().enumerate() {
        let mut c = String::new();
        let mut page_mcids = Vec::new();
        for (mcid, l) in lines.iter().enumerate() {
            let font = if l.kind.bold() { "F2" } else { "F1" };
            let _ = writeln!(
                c,
                "/{} <</MCID {mcid}>> BDC BT /{font} {} Tf {:.2} {:.2} Td {} Tj ET EMC",
                l.kind.tag(),
                l.kind.size(),
                l.x,
                l.y,
                pdf_string(&l.text)
            );
            block_mcrs[l.block].push((p, mcid));
            page_mcids.push(format!("{} 0 R", elem_obj(l.block)));
        }
        let footer = format!("Page {} of {}", p + 1, n_pages);
        let fw = width(&footer, 8.0, false);
        let _ = writeln!(c, "/Artifact <</Type /Pagination>> BDC BT /F1 8 Tf {:.2} {:.2} Td {} Tj ET EMC", PAGE_W - MARGIN - fw, MARGIN - 20.0, pdf_string(&footer));
        let _ = write!(parent_nums, "{p} [{}] ", page_mcids.join(" "));
        objects.push((content_obj(p), format!("<< /Length {} >>\nstream\n{c}endstream", c.len()).into_bytes()));
        objects.push((
            page_obj(p),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R /StructParents {p} /Tabs /S >>",
                content_obj(p)
            )
            .into_bytes(),
        ));
    }
    for (bi, b) in blocks.iter().enumerate() {
        let k: Vec<String> = block_mcrs[bi].iter().map(|(p, m)| format!("<< /Type /MCR /Pg {} 0 R /MCID {m} >>", page_obj(*p))).collect();
        objects.push((elem_obj(bi), format!("<< /Type /StructElem /S /{} /P 6 0 R /K [{}] >>", b.kind.tag(), k.join(" ")).into_bytes()));
    }
    let kids: Vec<String> = (0..n_pages).map(|p| format!("{} 0 R", page_obj(p))).collect();
    let elems: Vec<String> = (0..blocks.len()).map(|b| format!("{} 0 R", elem_obj(b))).collect();
    let title = format!("ACX check report: {}", r.files.first().map(|f| f.file.as_str()).unwrap_or("no files"));
    let created = r.checked_at.as_deref().map(|t| {
        let d: String = t.chars().filter(|c| c.is_ascii_digit()).take(14).collect();
        format!(" /CreationDate (D:{d}Z)")
    });
    objects.extend([
        (1, "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 5 0 R /MarkInfo << /Marked true >> /Lang (en-US) /ViewerPreferences << /DisplayDocTitle true >> >>".to_string().into_bytes()),
        (2, format!("<< /Type /Pages /Kids [{}] /Count {n_pages} >>", kids.join(" ")).into_bytes()),
        (3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec()),
        (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec()),
        (5, format!("<< /Type /StructTreeRoot /K 6 0 R /ParentTree 7 0 R /ParentTreeNextKey {n_pages} >>").into_bytes()),
        (6, format!("<< /Type /StructElem /S /Document /P 5 0 R /K [{}] >>", elems.join(" ")).into_bytes()),
        (7, format!("<< /Nums [{parent_nums}] >>").into_bytes()),
        (8, format!("<< /Title {} /Producer (OpenStage Narrate {}){} >>", text_string(&title), r.engine_version, created.unwrap_or_default()).into_bytes()),
    ]);
    objects.sort_by_key(|o| o.0);

    let mut out: Vec<u8> = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0usize; objects.len() + 1];
    for (n, body) in &objects {
        offsets[*n] = out.len();
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for off in &offsets[1..] {
        let _ = writeln!(x, "{off:010} 00000 n ");
    }
    let _ = write!(x, "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
    out.extend_from_slice(x.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_respects_the_width() {
        let lines = wrap("The quick brown fox jumps over the lazy dog again and again and again.", 10.0, false, 120.0);
        assert!(lines.len() > 1);
        for l in &lines {
            assert!(width(l, 10.0, false) <= 120.0, "{l}");
        }
    }

    /// Every xref entry points at its object, and the structure the screen reader needs is present.
    #[test]
    fn the_file_is_well_formed_and_tagged() {
        use crate::check::{self, CheckOptions};
        let dir = crate::testdir::TestDir::new("pdf");
        let p = dir.path("Chapter 1.wav");
        crate::wav::write_all(&p, crate::wav::WavFormat::pcm(44100, 1, 16), &vec![0.1; 44100 * 3]).unwrap();
        let mut r = check::check(&[p], &crate::profile::Profile::acx(), &CheckOptions::default());
        r.checked_at = Some("2026-11-27T10:00:00Z".into());
        let pdf = report_pdf(&r);
        // One character per byte, so string positions are file offsets.
        let text: String = pdf.iter().map(|&b| if b < 128 { b as char } else { '?' }).collect();
        assert!(text.starts_with("%PDF-1.7"));
        for needle in ["/StructTreeRoot 5 0 R", "/Marked true", "/Lang (en-US)", "/DisplayDocTitle true", "/S /H1", "/S /H3", "/Artifact", "/CreationDate (D:20261127100000Z)"] {
            assert!(text.contains(needle), "missing {needle}");
        }
        let start: usize = text[text.rfind("startxref").unwrap() + 10..].lines().next().unwrap().trim().parse().unwrap();
        assert!(text[start..].starts_with("xref"));
        for (n, line) in text[start..].lines().skip(3).take_while(|l| l.ends_with(" n ")).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(text[off..].starts_with(&format!("{} 0 obj", n + 1)), "object {} is not at {off}", n + 1);
        }
    }

    #[test]
    fn strings_are_escaped_and_encoded() {
        assert_eq!(pdf_string("a (b) \\ \u{2212}3 dB"), "(a \\(b\\) \\\\ -3 dB)");
        assert_eq!(pdf_string("caf\u{e9} \u{2014}"), "(caf\\351 \\227)");
        assert_eq!(text_string("Caf\u{e9}"), "<FEFF00430061006600E9>");
    }
}
