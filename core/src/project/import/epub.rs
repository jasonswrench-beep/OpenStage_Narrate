//! EPUB (checklist 3.04). The reading order is the spine; each spine document proposes a section, titled from the
//! navigation document (or the NCX) when it names that document, else from its first heading. Block elements become
//! blocks: headings, paragraphs, list items (flagged), tables (flagged), rules as scene breaks. Footnote markers and
//! footnote bodies are not spoken; they are flagged and noted. Pictures are flagged. Sidebars and other asides are
//! flagged for uncertain reading order. The file is only read.

use super::xml::{attr, events, Ev};
use super::{is_scene_break, tidy, Draft};
use crate::project::model::{BlockKind, Flag};
use std::collections::HashMap;
use std::io::Read;

type Read_ = Result<(Vec<Draft>, Option<String>, Vec<String>), String>;

fn part(z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let mut f = z.by_name(name).ok()?;
    let mut out = Vec::new();
    f.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Resolves `href` against the folder of `base` ("OEBPS/content.opf" + "text/ch1.xhtml").
fn join(base: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or("");
    let href = percent_decode(href);
    let mut parts: Vec<&str> = base.rsplit_once('/').map(|(d, _)| d.split('/').collect()).unwrap_or_default();
    for seg in href.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Spine document path → title, from the EPUB 3 navigation document or the EPUB 2 NCX.
fn toc_titles(z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, nav: Option<&str>, ncx: Option<&str>) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    if let Some(path) = nav {
        if let Some(ev) = part(z, path).and_then(|b| events(&b).ok()) {
            let mut in_toc = false;
            let mut depth = 0;
            let mut href: Option<String> = None;
            let mut text = String::new();
            for e in ev {
                match e {
                    Ev::Start { name, attrs } if name == "nav" => {
                        depth += 1;
                        if attr(&attrs, "epub:type") == Some("toc") || attr(&attrs, "type") == Some("toc") {
                            in_toc = true;
                        }
                    }
                    Ev::End { name } if name == "nav" => {
                        depth -= 1;
                        if depth == 0 {
                            in_toc = false;
                        }
                    }
                    Ev::Start { name, attrs } if in_toc && name == "a" => {
                        href = attr(&attrs, "href").map(|h| join(path, h));
                        text.clear();
                    }
                    Ev::Text(t) if href.is_some() => text.push_str(&t),
                    Ev::End { name } if name == "a" => {
                        if let Some(h) = href.take() {
                            titles.entry(h).or_insert_with(|| tidy(&text));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if titles.is_empty() {
        if let Some(path) = ncx {
            if let Some(ev) = part(z, path).and_then(|b| events(&b).ok()) {
                let mut label = String::new();
                let mut in_text = false;
                for e in ev {
                    match e {
                        Ev::Start { name, .. } if name == "navLabel" => label.clear(),
                        Ev::Start { name, .. } if name == "text" => in_text = true,
                        Ev::End { name } if name == "text" => in_text = false,
                        Ev::Text(t) if in_text => label.push_str(&t),
                        Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "content" => {
                            if let Some(src) = attr(&attrs, "src") {
                                titles.entry(join(path, src)).or_insert_with(|| tidy(&label));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    titles
}

const BLOCK: &[&str] = &["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "div", "section", "dd", "dt", "pre", "figcaption", "caption"];

/// Reads one XHTML document into drafts. Returns the drafts and how many footnote bodies were left out.
fn read_document(bytes: &[u8], origin: &str) -> Result<(Vec<Draft>, usize), String> {
    let ev = events(bytes)?;
    let mut drafts = Vec::new();
    let mut cur: Option<(BlockKind, String, Vec<Flag>)> = None;
    let mut skip = 0usize; // inside script, style, head, a footnote body or a noteref
    let mut aside = 0usize;
    let mut list = 0usize;
    let mut table: Option<(Vec<Vec<String>>, usize)> = None;
    let mut notes_left_out = 0;
    let flush = |cur: &mut Option<(BlockKind, String, Vec<Flag>)>, drafts: &mut Vec<Draft>| {
        if let Some((kind, text, flags)) = cur.take() {
            let text = tidy(&text);
            if text.is_empty() && !flags.contains(&Flag::Image) {
                return;
            }
            let kind = if kind == BlockKind::Paragraph && is_scene_break(&text) { BlockKind::SceneBreak } else { kind };
            drafts.push(Draft { kind, text, flags, origin: Some(origin.to_string()) });
        }
    };
    let flag = |cur: &mut Option<(BlockKind, String, Vec<Flag>)>, f: Flag| {
        let c = cur.get_or_insert((BlockKind::Paragraph, String::new(), Vec::new()));
        if !c.2.contains(&f) {
            c.2.push(f);
        }
    };
    for e in ev {
        if skip > 0 {
            match &e {
                Ev::Start { .. } => skip += 1,
                Ev::End { .. } => skip -= 1,
                _ => {}
            }
            continue;
        }
        match e {
            Ev::Start { name, attrs } => {
                let ty = attr(&attrs, "epub:type").unwrap_or("").to_string();
                let role = attr(&attrs, "role").unwrap_or("").to_string();
                let is_note = ["footnote", "endnote", "rearnote", "note"].iter().any(|t| ty.split_whitespace().any(|x| x == *t)) || role.contains("doc-footnote") || role.contains("doc-endnote");
                if matches!(name.as_str(), "head" | "script" | "style") || (is_note && name != "a") {
                    if is_note {
                        notes_left_out += 1;
                    }
                    skip = 1;
                    continue;
                }
                if name == "a" && (ty.contains("noteref") || role.contains("doc-noteref")) {
                    flag(&mut cur, Flag::Footnote);
                    skip = 1;
                    continue;
                }
                if name == "aside" || name == "nav" {
                    flush(&mut cur, &mut drafts);
                    aside += 1;
                    continue;
                }
                if name == "table" {
                    flush(&mut cur, &mut drafts);
                    table = Some((Vec::new(), 0));
                    continue;
                }
                if let Some((rows, _)) = table.as_mut() {
                    match name.as_str() {
                        "tr" => rows.push(Vec::new()),
                        "td" | "th" => {
                            if let Some(r) = rows.last_mut() {
                                r.push(String::new());
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                if name == "ul" || name == "ol" {
                    flush(&mut cur, &mut drafts);
                    list += 1;
                    continue;
                }
                if BLOCK.contains(&name.as_str()) {
                    flush(&mut cur, &mut drafts);
                    let kind = match name.as_bytes() {
                        [b'h', d @ b'1'..=b'6'] => BlockKind::Heading { level: d - b'0' },
                        _ => BlockKind::Paragraph,
                    };
                    let mut flags = Vec::new();
                    if name == "li" && list > 0 {
                        flags.push(Flag::ListItem);
                    }
                    if aside > 0 {
                        flags.push(Flag::UncertainOrder);
                    }
                    cur = Some((kind, String::new(), flags));
                }
            }
            Ev::Empty { name, .. } => match name.as_str() {
                "br" => {
                    if let Some(c) = cur.as_mut() {
                        c.1.push(' ');
                    }
                }
                "hr" => {
                    flush(&mut cur, &mut drafts);
                    drafts.push(Draft { kind: BlockKind::SceneBreak, text: String::new(), flags: Vec::new(), origin: Some(origin.to_string()) });
                }
                "img" | "image" | "svg" => flag(&mut cur, Flag::Image),
                _ => {}
            },
            Ev::End { name } => {
                if name == "table" {
                    if let Some((rows, _)) = table.take() {
                        let text = rows.iter().map(|r| r.iter().map(|c| tidy(c)).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>().join("; ");
                        drafts.push(Draft { kind: BlockKind::Table, text, flags: vec![Flag::Table], origin: Some(origin.to_string()) });
                    }
                    continue;
                }
                if table.is_some() {
                    continue;
                }
                if name == "aside" || name == "nav" {
                    flush(&mut cur, &mut drafts);
                    aside = aside.saturating_sub(1);
                } else if name == "ul" || name == "ol" {
                    flush(&mut cur, &mut drafts);
                    list = list.saturating_sub(1);
                } else if BLOCK.contains(&name.as_str()) {
                    flush(&mut cur, &mut drafts);
                }
            }
            Ev::Text(t) => {
                if let Some((rows, _)) = table.as_mut() {
                    if let Some(cell) = rows.last_mut().and_then(|r| r.last_mut()) {
                        cell.push_str(&t);
                    }
                } else if !t.trim().is_empty() || cur.is_some() {
                    cur.get_or_insert((BlockKind::Paragraph, String::new(), if aside > 0 { vec![Flag::UncertainOrder] } else { Vec::new() })).1.push_str(&t);
                }
            }
        }
    }
    flush(&mut cur, &mut drafts);
    Ok((drafts, notes_left_out))
}

pub fn read(bytes: &[u8]) -> Read_ {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("the EPUB cannot be opened: {e}"))?;
    let container = part(&mut z, "META-INF/container.xml").ok_or("the EPUB has no META-INF/container.xml")?;
    let opf_path = events(&container)?
        .into_iter()
        .find_map(|e| match e {
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "rootfile" => attr(&attrs, "full-path").map(String::from),
            _ => None,
        })
        .ok_or("the EPUB does not say where its package document is")?;
    let opf = events(&part(&mut z, &opf_path).ok_or("the EPUB's package document is missing")?)?;

    let mut items: HashMap<String, (String, String, String)> = HashMap::new(); // id -> (path, media type, properties)
    let mut spine: Vec<(String, bool)> = Vec::new();
    let mut ncx_id: Option<String> = None;
    let mut title: Option<String> = None;
    let mut in_title = false;
    let mut title_text = String::new();
    for e in &opf {
        match e {
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "item" => {
                if let (Some(id), Some(href)) = (attr(attrs, "id"), attr(attrs, "href")) {
                    items.insert(id.into(), (join(&opf_path, href), attr(attrs, "media-type").unwrap_or("").into(), attr(attrs, "properties").unwrap_or("").into()));
                }
            }
            Ev::Start { name, attrs } if name == "spine" => ncx_id = attr(attrs, "toc").map(String::from),
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "itemref" => {
                if let Some(id) = attr(attrs, "idref") {
                    spine.push((id.into(), attr(attrs, "linear") != Some("no")));
                }
            }
            Ev::Start { name, .. } if name == "title" && title.is_none() => in_title = true,
            Ev::End { name } if name == "title" && in_title => {
                in_title = false;
                title = Some(tidy(&title_text));
            }
            // A title can arrive in pieces (an entity such as &#x27; is a piece of its own): join them all.
            Ev::Text(t) if in_title => title_text.push_str(t),
            _ => {}
        }
    }
    let nav = items.values().find(|(_, _, p)| p.split_whitespace().any(|x| x == "nav")).map(|(p, _, _)| p.clone());
    let ncx = ncx_id.and_then(|id| items.get(&id).map(|i| i.0.clone()));
    let titles = toc_titles(&mut z, nav.as_deref(), ncx.as_deref());

    let mut drafts = Vec::new();
    let mut notes_left_out = 0;
    let mut nonlinear = 0;
    for (idref, linear) in spine {
        let Some((path, media, _)) = items.get(&idref) else { continue };
        if Some(path) == nav.as_ref() || !media.contains("html") {
            continue;
        }
        if !linear {
            nonlinear += 1;
        }
        let Some(doc) = part(&mut z, path) else { continue };
        let (mut d, left_out) = read_document(&doc, path).map_err(|e| format!("{path}: {e}"))?;
        notes_left_out += left_out;
        if d.iter().all(|x| x.text.is_empty()) {
            continue;
        }
        // Each document starts a section: make sure it begins with a heading carrying the table of contents' title.
        let toc = titles.get(path).cloned();
        match d.iter().position(|x| matches!(x.kind, BlockKind::Heading { .. })) {
            Some(0) => {}
            _ => {
                let heading = toc.unwrap_or_else(|| d.iter().find(|x| !x.text.is_empty()).map(|x| x.text.chars().take(60).collect()).unwrap_or_default());
                // The heading is not in the text: flag it so a person decides whether it is spoken.
                d.insert(0, Draft { kind: BlockKind::Heading { level: 1 }, text: heading, flags: vec![Flag::AddedHeading], origin: Some(format!("{path} (title from the table of contents)")) });
            }
        }
        // Headings inside one document: the first is the section's; demote any of the same level after it.
        let top = d.iter().find_map(|x| if let BlockKind::Heading { level } = x.kind { Some(level) } else { None }).unwrap_or(1);
        for (i, x) in d.iter_mut().enumerate() {
            if let BlockKind::Heading { level } = x.kind {
                x.kind = BlockKind::Heading { level: if i == 0 { 1 } else { (level - top + 2).max(2) } };
            }
        }
        drafts.extend(d);
    }
    let mut notices = Vec::new();
    if notes_left_out > 0 {
        notices.push(format!("{notes_left_out} footnote or endnote body(ies) were left out of the reading; the places that refer to them are marked."));
    }
    if nonlinear > 0 {
        notices.push(format!("{nonlinear} part(s) the EPUB marks as outside the main reading order were included; check whether they should be read."));
    }
    Ok((drafts, title, notices))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;

    /// A small EPUB writer for tests: (file name, title in the nav, XHTML body).
    pub fn epub(docs: &[(&str, &str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("mimetype", stored).unwrap();
            z.write_all(b"application/epub+zip").unwrap();
            z.start_file("META-INF/container.xml", o).unwrap();
            z.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
            let manifest: String = docs.iter().enumerate().map(|(i, (f, _, _))| format!("<item id=\"c{i}\" href=\"text/{f}\" media-type=\"application/xhtml+xml\"/>")).collect();
            let spine: String = (0..docs.len()).map(|i| format!("<itemref idref=\"c{i}\"/>")).collect();
            z.start_file("OEBPS/content.opf", o).unwrap();
            write!(z, r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Test Book</dc:title></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>{manifest}</manifest><spine><itemref idref="nav" linear="no"/>{spine}</spine></package>"#).unwrap();
            let links: String = docs.iter().map(|(f, t, _)| format!("<li><a href=\"text/{f}\">{t}</a></li>")).collect();
            z.start_file("OEBPS/nav.xhtml", o).unwrap();
            write!(z, r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol>{links}</ol></nav></body></html>"#).unwrap();
            for (f, _, body) in docs {
                z.start_file(format!("OEBPS/text/{f}"), o).unwrap();
                write!(z, r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>x</title><style>p{{}}</style></head><body>{body}</body></html>"#).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn spine_order_toc_titles_notes_and_flags() {
        let book = epub(&[
            ("one.xhtml", "Prologue", "<p>The ledger&nbsp;arrived<a epub:type=\"noteref\" href=\"#n1\">1</a>.</p><aside epub:type=\"footnote\" id=\"n1\"><p>A note.</p></aside><hr/><p>Then a<br/>line.</p>"),
            ("two.xhtml", "Chapter One", "<section><h2>Chapter One</h2><p>Forty-one lamps.</p><ul><li>a list</li></ul><table><tr><td>a</td><td>b</td></tr></table><p><img src=\"x.png\" alt=\"\"/></p><aside class=\"sidebar\"><p>Side.</p></aside><h2>A later heading</h2></section>"),
        ]);
        let (d, title, notices) = read(&book).unwrap();
        assert_eq!(title.as_deref(), Some("Test Book"));
        let got: Vec<(BlockKind, &str, Vec<Flag>)> = d.iter().map(|x| (x.kind.clone(), x.text.as_str(), x.flags.clone())).collect();
        assert_eq!(got[0], (BlockKind::Heading { level: 1 }, "Prologue", vec![Flag::AddedHeading]), "a title from the table of contents");
        assert_eq!(got[1], (BlockKind::Paragraph, "The ledger\u{00A0}arrived.", vec![Flag::Footnote]));
        assert_eq!(got[2].0, BlockKind::SceneBreak);
        assert_eq!(got[3].1, "Then a line.");
        assert_eq!(got[4], (BlockKind::Heading { level: 1 }, "Chapter One", vec![]));
        assert_eq!(got[5].1, "Forty-one lamps.");
        assert_eq!(got[6], (BlockKind::Paragraph, "a list", vec![Flag::ListItem]));
        assert_eq!(got[7], (BlockKind::Table, "a | b", vec![Flag::Table]));
        assert_eq!(got[8].2, vec![Flag::Image]);
        assert_eq!(got[9], (BlockKind::Paragraph, "Side.", vec![Flag::UncertainOrder]));
        assert_eq!(got[10].0, BlockKind::Heading { level: 2 }, "a second heading in a document does not start a section");
        assert!(notices.iter().any(|n| n.contains("footnote")));
    }
}
