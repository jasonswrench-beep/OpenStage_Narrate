//! Plain text and Markdown (checklist 3.03).
//!
//! Plain text: paragraphs are separated by blank lines; a file with no blank lines has one paragraph per line.
//! Headings are recognised by their words (a short line starting "Chapter", "Prologue", "Part", ...), which the import
//! notices say, since plain text has no headings of its own.
//!
//! Markdown: `#` and underlined headings, rules as scene breaks, emphasis and link markup removed from the spoken
//! text; lists, tables, pictures, code and footnotes are flagged.

use super::{is_scene_break, tidy, Draft};
use crate::project::model::{BlockKind, Flag};

type Read = Result<(Vec<Draft>, Option<String>, Vec<String>), String>;

fn decode(bytes: &[u8]) -> Result<String, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => Ok(s.replace("\r\n", "\n").replace('\r', "\n")),
        // Older Windows files are often Windows-1252: read them as such rather than refusing.
        Err(_) => Ok(bytes.iter().map(|&b| cp1252(b)).collect::<String>().replace("\r\n", "\n")),
    }
}

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

const HEADING_WORDS: &[&str] = &[
    "chapter", "prologue", "epilogue", "part", "book", "interlude", "afterword", "foreword", "preface", "introduction", "acknowledgments",
    "acknowledgements", "dedication", "author's note", "about the author", "appendix", "contents",
];

/// A short line that starts with a heading word ("Chapter Twelve", "PROLOGUE", "Part II: The Return").
pub fn looks_like_heading(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.chars().count() > 80 || t.ends_with(['.', ',', ';']) && !t.ends_with("...") {
        return false;
    }
    let lower = t.to_lowercase();
    HEADING_WORDS.iter().any(|w| {
        lower.strip_prefix(w).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':', '.', '-', '\u{2014}', '\u{2013}']) && rest.chars().count() < 60)
    })
}

pub fn read_text(bytes: &[u8]) -> Read {
    let s = decode(bytes)?;
    let has_blank = s.split('\n').any(|l| l.trim().is_empty()) && s.trim().contains("\n\n");
    let paragraphs: Vec<String> = if has_blank {
        s.split("\n\n").flat_map(|p| p.split("\n \n")).map(tidy).filter(|p| !p.is_empty()).collect()
    } else {
        s.lines().map(tidy).filter(|p| !p.is_empty()).collect()
    };
    let mut drafts = Vec::new();
    let mut found = 0;
    for (i, p) in paragraphs.into_iter().enumerate() {
        let origin = Some(format!("paragraph {}", i + 1));
        let kind = if is_scene_break(&p) {
            BlockKind::SceneBreak
        } else if looks_like_heading(&p) {
            found += 1;
            BlockKind::Heading { level: 1 }
        } else {
            BlockKind::Paragraph
        };
        drafts.push(Draft { kind, text: p, flags: Vec::new(), origin });
    }
    let mut notices = vec!["Plain text has no headings of its own: chapters were found by their words (Chapter, Prologue, Part...). Check each one.".to_string()];
    if found == 0 {
        notices.clear();
    }
    Ok((drafts, None, notices))
}

/// Removes inline Markdown from spoken text: emphasis, code marks, links (keeping their words), pictures and footnote
/// markers (flagged).
fn inline(text: &str, flags: &mut Vec<Flag>) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // ![alt](src): a picture, not spoken.
        if c == '!' && chars.get(i + 1) == Some(&'[') {
            if let Some(end) = find_link_end(&chars, i + 1) {
                if !flags.contains(&Flag::Image) {
                    flags.push(Flag::Image);
                }
                i = end;
                continue;
            }
        }
        // [^1]: a footnote marker.
        if c == '[' && chars.get(i + 1) == Some(&'^') {
            if let Some(close) = chars[i..].iter().position(|&x| x == ']') {
                if !flags.contains(&Flag::Footnote) {
                    flags.push(Flag::Footnote);
                }
                i += close + 1;
                continue;
            }
        }
        // [words](url): keep the words.
        if c == '[' {
            if let Some(close) = chars[i..].iter().position(|&x| x == ']').map(|p| p + i) {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(end) = chars[close..].iter().position(|&x| x == ')') {
                        out.extend(&chars[i + 1..close]);
                        i = close + end + 1;
                        continue;
                    }
                }
            }
        }
        // Emphasis and code marks: * _ ` when they wrap words (an intraword underscore stays).
        if c == '*' || c == '`' || (c == '_' && !(i > 0 && chars[i - 1].is_alphanumeric() && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()))) {
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    tidy(&out)
}

fn find_link_end(chars: &[char], open: usize) -> Option<usize> {
    let close = chars[open..].iter().position(|&x| x == ']')? + open;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    Some(chars[close..].iter().position(|&x| x == ')')? + close + 1)
}

pub fn read_markdown(bytes: &[u8]) -> Read {
    let s = decode(bytes)?;
    let lines: Vec<&str> = s.split('\n').collect();
    let mut drafts: Vec<Draft> = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut para_flags: Vec<Flag> = Vec::new();
    let mut para_line = 0;
    let mut notices = Vec::new();
    let mut in_code = false;
    let mut footnotes = 0;

    fn flush(drafts: &mut Vec<Draft>, para: &mut Vec<String>, flags: &mut Vec<Flag>, line: usize) {
        if para.is_empty() {
            return;
        }
        let joined = para.join(" ");
        let mut f = std::mem::take(flags);
        let text = inline(&joined, &mut f);
        para.clear();
        if text.is_empty() && f.is_empty() {
            return;
        }
        drafts.push(Draft { kind: BlockKind::Paragraph, text, flags: f, origin: Some(format!("line {line}")) });
    }

    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        let n = i + 1;
        if t.starts_with("```") || t.starts_with("~~~") && !is_scene_break(t) {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            drafts.push(Draft { kind: BlockKind::Paragraph, text: tidy(t), flags: vec![Flag::UncertainOrder], origin: Some(format!("line {n} (code)")) });
            i += 1;
            continue;
        }
        if t.is_empty() {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            i += 1;
            continue;
        }
        if t.starts_with("<!--") {
            // An HTML comment: skip to its end.
            while i < lines.len() && !lines[i].contains("-->") {
                i += 1;
            }
            i += 1;
            continue;
        }
        if t.starts_with("[^") && t.contains("]:") {
            footnotes += 1;
            i += 1;
            continue;
        }
        // ATX heading.
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && t.chars().nth(hashes).is_none_or(|c| c == ' ') {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            let mut f = Vec::new();
            let text = inline(t[hashes..].trim().trim_end_matches('#').trim(), &mut f);
            drafts.push(Draft { kind: BlockKind::Heading { level: hashes as u8 }, text, flags: f, origin: Some(format!("line {n}")) });
            i += 1;
            continue;
        }
        // Setext heading: a text line underlined with === or ---.
        if !para.is_empty() && para.len() == 1 {
            let u = t;
            if !u.is_empty() && (u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-') && u.len() >= 2) {
                let level = if u.starts_with('=') { 1 } else { 2 };
                let mut f = std::mem::take(&mut para_flags);
                let text = inline(&para.pop().unwrap(), &mut f);
                drafts.push(Draft { kind: BlockKind::Heading { level }, text, flags: f, origin: Some(format!("line {para_line}")) });
                i += 1;
                continue;
            }
        }
        if is_scene_break(t) {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            drafts.push(Draft { kind: BlockKind::SceneBreak, text: t.into(), flags: Vec::new(), origin: Some(format!("line {n}")) });
            i += 1;
            continue;
        }
        if t.starts_with('|') {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row = lines[i].trim();
                if !row.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                    rows.push(row.trim_matches('|').split('|').map(|c| c.trim()).collect::<Vec<_>>().join(" | "));
                }
                i += 1;
            }
            drafts.push(Draft { kind: BlockKind::Table, text: rows.join("; "), flags: vec![Flag::Table], origin: Some(format!("line {n}")) });
            continue;
        }
        // List items and quotes.
        let mut body = t.to_string();
        let mut item = false;
        if let Some(rest) = body.strip_prefix("> ").or(body.strip_prefix('>')) {
            body = rest.trim().to_string();
        }
        let digits = body.chars().take_while(|c| c.is_ascii_digit()).count();
        if body.starts_with("- ") || body.starts_with("* ") || body.starts_with("+ ") {
            body = body[2..].to_string();
            item = true;
        } else if digits > 0 && body[digits..].starts_with(". ") {
            body = body[digits + 2..].to_string();
            item = true;
        }
        if item {
            flush(&mut drafts, &mut para, &mut para_flags, para_line);
            let mut f = vec![Flag::ListItem];
            let text = inline(&body, &mut f);
            drafts.push(Draft { kind: BlockKind::Paragraph, text, flags: f, origin: Some(format!("line {n}")) });
            i += 1;
            continue;
        }
        if para.is_empty() {
            para_line = n;
        }
        para.push(body);
        i += 1;
    }
    flush(&mut drafts, &mut para, &mut para_flags, para_line);
    if footnotes > 0 {
        notices.push(format!("{footnotes} footnote definition(s) were left out of the reading; the places that refer to them are marked."));
    }
    // A single level-1 heading over level-2 chapters is the book's title.
    let h1: Vec<usize> = drafts.iter().enumerate().filter(|(_, d)| d.kind == BlockKind::Heading { level: 1 }).map(|(i, _)| i).collect();
    let has_h2 = drafts.iter().any(|d| d.kind == BlockKind::Heading { level: 2 });
    let mut title = None;
    if h1.len() == 1 && has_h2 {
        title = Some(drafts[h1[0]].text.clone());
        drafts[h1[0]].kind = BlockKind::Heading { level: 0 };
    }
    Ok((drafts, title, notices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_paragraphs_headings_and_breaks() {
        let (d, _, notices) = read_text(b"CHAPTER ONE\n\nIt was a\ndark night.\n\n* * *\n\nChapter 2: The Bridge\n\nMarisol walked.\n").unwrap();
        let kinds: Vec<_> = d.iter().map(|x| (&x.kind, x.text.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (&BlockKind::Heading { level: 1 }, "CHAPTER ONE"),
                (&BlockKind::Paragraph, "It was a dark night."),
                (&BlockKind::SceneBreak, "* * *"),
                (&BlockKind::Heading { level: 1 }, "Chapter 2: The Bridge"),
                (&BlockKind::Paragraph, "Marisol walked."),
            ]
        );
        assert_eq!(notices.len(), 1);
        // One paragraph per line when there are no blank lines; Windows-1252 bytes are read, not refused.
        let (d, _, _) = read_text(b"Prologue\r\nThe ledger arrived.\r\nShe opened it \x93slowly\x94.").unwrap();
        assert_eq!(d.len(), 3);
        assert_eq!(d[2].text, "She opened it \u{201C}slowly\u{201D}.");
        assert!(!looks_like_heading("Chapter after chapter, she read on until the lamps went out and the street was dark."));
        assert!(!looks_like_heading("Part of her wanted to stay."));
    }

    #[test]
    fn markdown_structure_and_flags() {
        let md = "# The Ledger\n\n## Prologue\n\nThe *ledger* arrived on a [Tuesday](http://x).[^1]\n\n---\n\n## Chapter One\n\n- a list item\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n![cover](c.png)\n\nUnder_score stays.\n\n[^1]: A note.\n";
        let (d, title, notices) = read_markdown(md.as_bytes()).unwrap();
        assert_eq!(title.as_deref(), Some("The Ledger"));
        assert_eq!(d[1].kind, BlockKind::Heading { level: 2 });
        assert_eq!(d[2].text, "The ledger arrived on a Tuesday.");
        assert_eq!(d[2].flags, vec![Flag::Footnote]);
        assert_eq!(d[3].kind, BlockKind::SceneBreak);
        assert_eq!((d[5].text.as_str(), &d[5].flags), ("a list item", &vec![Flag::ListItem]));
        assert_eq!((&d[6].kind, d[6].text.as_str()), (&BlockKind::Table, "a | b; 1 | 2"));
        assert_eq!(d[7].flags, vec![Flag::Image]);
        assert_eq!(d[8].text, "Under_score stays.");
        assert_eq!(notices.len(), 1);
    }
}
