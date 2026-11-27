//! Word documents (.docx) (checklist 3.04). Headings come from paragraph styles (by their names in styles.xml, so
//! "Heading 1" is found whatever its id) or outline levels; "Title" is the book's title. Tracked changes are read as
//! if accepted (insertions in, deletions out) and flagged. Footnotes, comments, pictures, tables, list items and text
//! boxes are flagged for a person. The document is only read.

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

/// Style id → heading level (0 for the title). From each style's name ("heading 2", "Title") or outline level.
fn heading_styles(styles: &[u8]) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    let Ok(ev) = events(styles) else { return map };
    let mut id: Option<String> = None;
    let mut level: Option<u8> = None;
    for e in ev {
        match e {
            Ev::Start { name, attrs } if name == "style" => {
                id = attr(&attrs, "w:styleId").map(String::from);
                level = None;
            }
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "name" && id.is_some() => {
                let n = attr(&attrs, "w:val").unwrap_or("").to_lowercase();
                if n == "title" {
                    level = Some(0);
                } else if let Some(d) = n.strip_prefix("heading ").and_then(|d| d.trim().parse::<u8>().ok()) {
                    level = Some(d);
                }
            }
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "outlineLvl" && id.is_some() && level.is_none() => {
                if let Some(v) = attr(&attrs, "w:val").and_then(|v| v.parse::<u8>().ok()) {
                    if v < 9 {
                        level = Some(v + 1);
                    }
                }
            }
            Ev::End { name } if name == "style" => {
                if let (Some(i), Some(l)) = (id.take(), level.take()) {
                    map.insert(i, l);
                }
            }
            _ => {}
        }
    }
    map
}

#[derive(Default)]
struct Para {
    text: String,
    style: Option<String>,
    outline: Option<u8>,
    flags: Vec<Flag>,
    list: bool,
    in_textbox: bool,
}

impl Para {
    fn flag(&mut self, f: Flag) {
        if !self.flags.contains(&f) {
            self.flags.push(f);
        }
    }
}

pub fn read(bytes: &[u8]) -> Read_ {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("the Word file cannot be opened: {e}"))?;
    let doc = part(&mut z, "word/document.xml").ok_or("the Word file has no document (word/document.xml)")?;
    let styles = part(&mut z, "word/styles.xml").map(|s| heading_styles(&s)).unwrap_or_default();
    let ev = events(&doc)?;

    let mut drafts: Vec<Draft> = Vec::new();
    let mut stack: Vec<Para> = Vec::new();
    let mut table_depth = 0usize;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut table_flags: Vec<Flag> = Vec::new();
    let mut in_del = 0usize;
    let mut in_ins = 0usize;
    let mut in_text = false;
    let mut in_instr = false;
    let mut textbox_depth = 0usize;
    let mut paragraph_no = 0usize;
    let mut title = None;
    let mut tracked = 0;

    for e in ev {
        match e {
            Ev::Start { name, .. } if name == "p" => {
                paragraph_no += 1;
                stack.push(Para { in_textbox: textbox_depth > 0, ..Default::default() });
            }
            Ev::Empty { name, .. } if name == "p" => {
                paragraph_no += 1;
            }
            Ev::End { name } if name == "p" => {
                let Some(p) = stack.pop() else { continue };
                let text = tidy(&p.text);
                if table_depth > 0 {
                    if let Some(row) = table_rows.last_mut() {
                        if let Some(cell) = row.last_mut() {
                            if !text.is_empty() {
                                if !cell.is_empty() {
                                    cell.push(' ');
                                }
                                cell.push_str(&text);
                            }
                        }
                    }
                    for f in p.flags {
                        if !table_flags.contains(&f) {
                            table_flags.push(f);
                        }
                    }
                    continue;
                }
                if text.is_empty() && !p.flags.contains(&Flag::Image) {
                    continue;
                }
                let level = p.style.as_ref().and_then(|s| styles.get(s).copied()).or(p.outline.map(|o| o + 1));
                let mut flags = p.flags;
                if p.list {
                    flags.push(Flag::ListItem);
                }
                if p.in_textbox && !flags.contains(&Flag::UncertainOrder) {
                    flags.push(Flag::UncertainOrder);
                }
                let kind = match level {
                    Some(0) => {
                        if title.is_none() {
                            title = Some(text.clone());
                        }
                        BlockKind::Heading { level: 0 }
                    }
                    Some(l) => BlockKind::Heading { level: l },
                    None if is_scene_break(&text) => BlockKind::SceneBreak,
                    None => BlockKind::Paragraph,
                };
                drafts.push(Draft { kind, text, flags, origin: Some(format!("paragraph {paragraph_no}")) });
            }
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "pStyle" => {
                if let Some(p) = stack.last_mut() {
                    p.style = attr(&attrs, "w:val").map(String::from);
                }
            }
            Ev::Start { name, attrs } | Ev::Empty { name, attrs } if name == "outlineLvl" => {
                if let (Some(p), Some(v)) = (stack.last_mut(), attr(&attrs, "w:val").and_then(|v| v.parse::<u8>().ok())) {
                    if v < 9 {
                        p.outline = Some(v);
                    }
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "numPr" => {
                if let Some(p) = stack.last_mut() {
                    p.list = true;
                }
            }
            Ev::Start { name, .. } if name == "tbl" => {
                table_depth += 1;
                if table_depth == 1 {
                    table_rows.clear();
                    table_flags = vec![Flag::Table];
                }
            }
            Ev::End { name } if name == "tbl" => {
                table_depth = table_depth.saturating_sub(1);
                if table_depth == 0 {
                    let text = table_rows.iter().map(|r| r.iter().map(|c| c.trim()).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>().join("; ");
                    drafts.push(Draft { kind: BlockKind::Table, text, flags: std::mem::take(&mut table_flags), origin: Some(format!("table after paragraph {paragraph_no}")) });
                }
            }
            Ev::Start { name, .. } if name == "tr" && table_depth == 1 => table_rows.push(Vec::new()),
            Ev::Start { name, .. } if name == "tc" && table_depth == 1 => {
                if let Some(r) = table_rows.last_mut() {
                    r.push(String::new());
                }
            }
            Ev::Start { name, .. } if name == "txbxContent" => textbox_depth += 1,
            Ev::End { name } if name == "txbxContent" => textbox_depth = textbox_depth.saturating_sub(1),
            Ev::Start { name, .. } if name == "ins" => {
                in_ins += 1;
                tracked += 1;
                if let Some(p) = stack.last_mut() {
                    p.flag(Flag::TrackedChanges);
                }
            }
            Ev::End { name } if name == "ins" => in_ins = in_ins.saturating_sub(1),
            Ev::Start { name, .. } if name == "del" => {
                in_del += 1;
                tracked += 1;
                if let Some(p) = stack.last_mut() {
                    p.flag(Flag::TrackedChanges);
                }
            }
            Ev::End { name } if name == "del" => in_del = in_del.saturating_sub(1),
            Ev::Start { name, .. } if name == "t" => in_text = true,
            Ev::End { name } if name == "t" => in_text = false,
            Ev::Start { name, .. } if name == "instrText" => in_instr = true,
            Ev::End { name } if name == "instrText" => in_instr = false,
            Ev::Text(t) if in_text && in_del == 0 && !in_instr => {
                if let Some(p) = stack.last_mut() {
                    p.text.push_str(&t);
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "tab" || name == "br" || name == "cr" => {
                if let Some(p) = stack.last_mut() {
                    p.text.push(' ');
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "noBreakHyphen" => {
                if let Some(p) = stack.last_mut() {
                    p.text.push('\u{2011}');
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "footnoteReference" || name == "endnoteReference" => {
                if let Some(p) = stack.last_mut() {
                    p.flag(Flag::Footnote);
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "commentReference" || name == "commentRangeStart" => {
                if let Some(p) = stack.last_mut() {
                    p.flag(Flag::Comment);
                }
            }
            Ev::Start { name, .. } | Ev::Empty { name, .. } if name == "drawing" || name == "pict" => {
                if let Some(p) = stack.last_mut() {
                    p.flag(Flag::Image);
                }
            }
            _ => {}
        }
    }
    let _ = in_ins;
    let mut notices = Vec::new();
    if tracked > 0 {
        notices.push(format!(
            "The document has {tracked} tracked change(s). The text is read as if they were all accepted; the passages are marked. Accept or reject them in Word and import again if that is not what should be read."
        ));
    }
    Ok((drafts, title, notices))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;

    /// A small Word document writer for tests: a list of (style id, paragraph XML body).
    pub fn docx(body: &str) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("[Content_Types].xml", o).unwrap();
            z.write_all(b"<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>").unwrap();
            z.start_file("word/styles.xml", o).unwrap();
            z.write_all(br#"<?xml version="1.0"?><w:styles xmlns:w="w"><w:style w:styleId="Titel"><w:name w:val="Title"/></w:style><w:style w:styleId="berschrift1"><w:name w:val="heading 1"/></w:style><w:style w:styleId="Chap"><w:name w:val="Chapter Head"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style></w:styles>"#).unwrap();
            z.start_file("word/document.xml", o).unwrap();
            write!(z, r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    pub fn p(style: Option<&str>, runs: &str) -> String {
        let ppr = style.map(|s| format!("<w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>")).unwrap_or_default();
        format!("<w:p>{ppr}{runs}</w:p>")
    }

    pub fn r(text: &str) -> String {
        format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
    }

    #[test]
    fn styles_tracked_changes_and_flags() {
        let body = [
            p(Some("Titel"), &r("The Ledger")),
            p(Some("berschrift1"), &r("Prologue")),
            p(None, &format!("{}<w:del><w:r><w:delText>old </w:delText></w:r></w:del><w:ins><w:r><w:t>new </w:t></w:r></w:ins>{}", r("The "), r("ledger&#8217;s word."))),
            p(None, &format!("{}<w:r><w:footnoteReference w:id=\"1\"/></w:r>", r("Footnoted."))),
            p(None, &r("* * *")),
            p(Some("Chap"), &r("Chapter One")),
            "<w:tbl><w:tr><w:tc>".to_string() + &p(None, &r("Name")) + "</w:tc><w:tc>" + &p(None, &r("Lamp")) + "</w:tc></w:tr><w:tr><w:tc>" + &p(None, &r("Teodor")) + "</w:tc><w:tc>" + &p(None, &r("42")) + "</w:tc></w:tr></w:tbl>",
            p(None, &format!("{}<w:r><w:drawing/></w:r>", r("With picture."))),
            "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/></w:numPr></w:pPr>".to_string() + &r("Item") + "</w:p>",
            "<w:p><w:r><w:pict><w:txbxContent>".to_string() + &p(None, &r("Sidebar text")) + "</w:txbxContent></w:pict></w:r>" + &r("Main text.") + "</w:p>",
            p(None, ""),
        ]
        .concat();
        let (d, title, notices) = read(&docx(&body)).unwrap();
        assert_eq!(title.as_deref(), Some("The Ledger"));
        let got: Vec<(BlockKind, &str, Vec<Flag>)> = d.iter().map(|x| (x.kind.clone(), x.text.as_str(), x.flags.clone())).collect();
        assert_eq!(got[0], (BlockKind::Heading { level: 0 }, "The Ledger", vec![]));
        assert_eq!(got[1], (BlockKind::Heading { level: 1 }, "Prologue", vec![]));
        assert_eq!(got[2], (BlockKind::Paragraph, "The new ledger\u{2019}s word.", vec![Flag::TrackedChanges]));
        assert_eq!(got[3], (BlockKind::Paragraph, "Footnoted.", vec![Flag::Footnote]));
        assert_eq!(got[4].0, BlockKind::SceneBreak);
        assert_eq!(got[5], (BlockKind::Heading { level: 1 }, "Chapter One", vec![]), "an outline level makes a heading");
        assert_eq!(got[6], (BlockKind::Table, "Name | Lamp; Teodor | 42", vec![Flag::Table]));
        assert_eq!(got[7], (BlockKind::Paragraph, "With picture.", vec![Flag::Image]));
        assert_eq!(got[8], (BlockKind::Paragraph, "Item", vec![Flag::ListItem]));
        assert_eq!(got[9], (BlockKind::Paragraph, "Sidebar text", vec![Flag::UncertainOrder]));
        assert_eq!(got[10], (BlockKind::Paragraph, "Main text.", vec![Flag::Image]));
        assert_eq!(d.len(), 11, "empty paragraphs are left out");
        assert_eq!(notices.len(), 1);
    }
}
