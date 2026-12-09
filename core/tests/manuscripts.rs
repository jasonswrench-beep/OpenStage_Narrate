//! Phase 03's manuscript fixtures and gate (checklists 3.09 and the phase gate): the benchmark book in Word, EPUB and
//! Markdown; a revised manuscript; an awkward Word chapter; a 300-page manuscript; Unicode; and a project moved to
//! another folder. Every fixture is generated here or is the committed benchmark script, so nothing private is used.

use narrate_core::project::import::{self, Preview};
use narrate_core::project::*;
use std::io::Write;
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/manuscripts").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn benchmark(ext: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../fixtures/benchmark/the-lamplighters-ledger.{ext}"))
}

/// The spoken text of a preview: headings and paragraphs, without scene breaks or the book's title.
fn spoken(p: &Preview) -> Vec<String> {
    p.drafts.iter().filter(|d| !matches!(d.kind, BlockKind::SceneBreak | BlockKind::Heading { level: 0 })).map(|d| d.text.clone()).collect()
}

fn copy_dir(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else if e.file_name() != ".lock" {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

#[test]
fn the_benchmark_reads_the_same_from_word_epub_and_markdown() {
    let word = import::preview(&benchmark("docx")).unwrap();
    let epub = import::preview(&benchmark("epub")).unwrap();
    let md = import::preview(&benchmark("md")).unwrap();
    for p in [&word, &epub, &md] {
        assert_eq!(p.title.as_deref(), Some("The Lamplighter's Ledger"), "{:?}", p.kind);
        let headings: Vec<&str> = p.sections.iter().map(|s| s.spoken_heading.as_str()).collect();
        assert_eq!(headings, vec!["Prologue", "Chapter One", "Chapter Two"], "{:?}", p.kind);
        assert_eq!(p.drafts.iter().filter(|d| d.kind == BlockKind::SceneBreak).count(), 1, "{:?}: one scene break", p.kind);
        assert!(p.flagged().is_empty(), "{:?}: nothing to flag in the benchmark: {:?}", p.kind, p.flagged());
    }
    for p in [&word, &md] {
        // The title page is not read as the start of the prologue: the opening credits say the title.
        let first = &p.drafts[p.section_range(0)][0];
        assert_eq!(first.text, "Prologue", "{:?}", p.kind);
        assert!(p.notices.iter().any(|n| n.contains("title page")), "{:?}: {:?}", p.kind, p.notices);
    }
    assert_eq!(spoken(&word), spoken(&md), "Word and Markdown give the same spoken text");
    assert_eq!(spoken(&epub), spoken(&md), "EPUB and Markdown give the same spoken text");
    assert!(spoken(&md).iter().any(|t| t.contains("Marisol Achterberg")));
}

/// The phase gate: create and approve an ordered project from the benchmark, then restart, reopen it in another
/// folder, and find the same outline, notes and reading position.
#[test]
fn gate_create_approve_restart_and_reopen_elsewhere() {
    let d = dir("gate");
    let root = d.join("Lamplighter");
    let source = benchmark("docx");
    let source_hash = std::fs::read(&source).unwrap();
    let preview = import::preview(&source).unwrap();
    let (outline, notes, reading, lock) = {
        let mut p = Project::create(&root, "Untitled").unwrap();
        let c = import::commit(&mut p, &source, &preview).unwrap();
        assert_eq!(p.manifest.title, "The Lamplighter's Ledger", "the title comes from the manuscript");
        p.apply(Op::SetDetails { title: p.manifest.title.clone(), author: "OpenStage benchmark".into(), narrator: "The owner".into(), copyright: String::new() }).unwrap();
        p.apply(Op::AddSection { index: 0, role: SectionRole::OpeningCredits, spoken_heading: "Opening Credits".into() }).unwrap();
        p.apply(Op::LockRevision { revision: c.revision.clone() }).unwrap();
        let ch1 = p.manifest.sections.iter().find(|s| s.spoken_heading == "Chapter One").unwrap().clone();
        p.apply(Op::AddNote {
            kind: NoteKind::Pronunciation { word: "Achterberg".into(), respelling: "AHKH-ter-berg".into() },
            applies_to: NoteTarget::Book,
            text: "ch as in loch".into(),
            reference: None,
            link: None,
        })
        .unwrap();
        p.apply(Op::AddNote { kind: NoteKind::Viewpoint, applies_to: NoteTarget::Section(ch1.id.clone()), text: "Marisol".into(), reference: None, link: None }).unwrap();
        p.apply(Op::SetReading { position: ReadingPosition { section: ch1.id.clone(), block: ch1.blocks[3].clone(), offset: 17 } }).unwrap();
        p.save().unwrap();
        let names: Vec<(SectionRole, String, String)> = p.manifest.sections.iter().map(|s| (s.role, s.spoken_heading.clone(), s.file_name.clone())).collect();
        assert_eq!(
            names,
            vec![
                (SectionRole::OpeningCredits, "Opening Credits".into(), "01 Opening Credits".into()),
                (SectionRole::Chapter, "Prologue".into(), "02 Prologue".into()),
                (SectionRole::Chapter, "Chapter One".into(), "03 Chapter One".into()),
                (SectionRole::Chapter, "Chapter Two".into(), "04 Chapter Two".into()),
            ]
        );
        (p.manifest.sections.clone(), p.manifest.notes.clone(), p.manifest.reading.clone(), p.manifest.recording_revision.clone())
    };
    assert_eq!(std::fs::read(&source).unwrap(), source_hash, "the manuscript file was only read");

    // Restart, in another folder.
    let moved = d.join("Moved elsewhere").join("Lamplighter copy");
    copy_dir(&root, &moved);
    let (p, report) = Project::open(&moved).unwrap();
    assert!(report.missing.is_empty(), "{:?}", report.missing);
    assert_eq!(p.manifest.sections, outline);
    assert_eq!(p.manifest.notes, notes);
    assert_eq!(p.manifest.reading, reading);
    assert_eq!(p.manifest.recording_revision, lock);
    let rev = p.manifest.revision(lock.as_ref().unwrap()).unwrap();
    assert!(rev.locked);
    let blocks = p.blocks(&rev.id).unwrap();
    let reading_block = blocks.iter().find(|b| b.id == reading.as_ref().unwrap().block).unwrap();
    assert!(!reading_block.text.is_empty(), "the reading position points at real text: {}", reading_block.text);
    // The copy of the manuscript inside the project is the original, byte for byte.
    assert_eq!(std::fs::read(moved.join(&rev.source.file)).unwrap(), source_hash);
}

#[test]
fn a_revised_manuscript_keeps_what_did_not_change() {
    let d = dir("revision");
    let root = d.join("Book");
    let original = benchmark("md");
    let mut p = Project::create(&root, "Book").unwrap();
    let first = import::commit(&mut p, &original, &import::preview(&original).unwrap()).unwrap();
    p.apply(Op::LockRevision { revision: first.revision.clone() }).unwrap();
    let old_blocks = p.blocks(&first.revision).unwrap();
    let id_of = |text: &str| old_blocks.iter().find(|b| b.text.contains(text)).unwrap().id.clone();
    let lamps = id_of("Forty-one lamps.");
    let sweeping = id_of("was sweeping the step");
    let nothing_more = id_of("Marisol touched the post.");
    p.apply(Op::AddNote { kind: NoteKind::General, applies_to: NoteTarget::Block(nothing_more.clone()), text: "slow here".into(), reference: None, link: None }).unwrap();

    // The author's revision: one sentence changed, one paragraph removed, one added.
    let text = std::fs::read_to_string(&original).unwrap();
    let revised = text
        .replace("Forty-one lamps.", "Forty-one lamps, and one more.")
        .replace("Marisol touched the post. It was cold, and faintly damp, and entirely ordinary.\n\n", "")
        .replace("## Chapter Two\n\n", "## Chapter Two\n\nRain had come in off the river by the time they reached the garden.\n\n");
    assert_ne!(revised, text);
    let revised_path = d.join("the-lamplighters-ledger-v2.md");
    std::fs::write(&revised_path, &revised).unwrap();
    let second = import::commit(&mut p, &revised_path, &import::preview(&revised_path).unwrap()).unwrap();
    let c = second.changes.unwrap();
    assert_eq!(c.changed.len(), 1, "{:?}", c.changed);
    assert!(c.changed[0].after.contains("and one more"));
    assert_eq!(c.removed.len(), 1);
    assert_eq!(c.removed[0].id, nothing_more);
    assert_eq!(c.added.len(), 1);
    let new_blocks = p.blocks(&second.revision).unwrap();
    assert!(new_blocks.iter().any(|b| b.id == sweeping), "an unchanged passage keeps its id");
    let changed = new_blocks.iter().find(|b| b.text.contains("and one more")).unwrap();
    assert_eq!(changed.id, first_line_id(&old_blocks, "Forty-one lamps."), "a changed passage keeps its id");
    let _ = lamps;
    // The recording stays against the locked first revision, which is still there to read.
    assert_eq!(p.manifest.recording_revision.as_ref(), Some(&first.revision));
    assert_eq!(p.manifest.current_revision.as_ref(), Some(&second.revision));
    assert_eq!(p.blocks(&first.revision).unwrap(), old_blocks, "a locked revision never changes");
    assert_eq!(revision::orphaned_notes(&p.manifest).len(), 1, "a note on the removed passage is kept and reported");
    let ch2 = p.manifest.sections.iter().find(|s| s.spoken_heading == "Chapter Two").unwrap();
    let added = new_blocks.iter().find(|b| b.text.starts_with("Rain had come")).unwrap();
    assert_eq!(ch2.blocks[1], added.id, "the new paragraph joins the chapter it is in");
}

fn first_line_id(blocks: &[Block], text: &str) -> String {
    blocks.iter().find(|b| b.text.contains(text)).unwrap().id.clone()
}

/// A small Word writer for the awkward chapter (tracked changes, a footnote, a table, a text box, a list).
fn docx(body: &str) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("word/styles.xml", o).unwrap();
        z.write_all(br#"<w:styles xmlns:w="w"><w:style w:styleId="H1"><w:name w:val="heading 1"/></w:style></w:styles>"#).unwrap();
        z.start_file("word/document.xml", o).unwrap();
        write!(z, r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#).unwrap();
        z.finish().unwrap();
    }
    buf.into_inner()
}
fn wp(style: &str, inner: &str) -> String {
    let ppr = if style.is_empty() { String::new() } else { format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>") };
    format!("<w:p>{ppr}{inner}</w:p>")
}
fn wr(t: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}

#[test]
fn an_awkward_chapter_is_flagged_and_its_preview_can_be_corrected() {
    let d = dir("awkward");
    let body = [
        wp("H1", &wr("Chapter Seven: Ægir's Café — 第七章")),
        wp("", &format!("{}<w:ins><w:r><w:t>quietly </w:t></w:r></w:ins>{}", wr("She closed the door "), wr("behind her."))),
        wp("", &format!("{}<w:r><w:footnoteReference w:id=\"2\"/></w:r>", wr("The ledger was older than the town."))),
        "<w:tbl><w:tr><w:tc>".to_string() + &wp("", &wr("Lamp")) + "</w:tc><w:tc>" + &wp("", &wr("Lit")) + "</w:tc></w:tr></w:tbl>",
        "<w:p><w:r><w:pict><w:txbxContent>".to_string() + &wp("", &wr("A sidebar about lamps.")) + "</w:txbxContent></w:pict></w:r></w:p>",
        "<w:p><w:pPr><w:numPr/></w:pPr>".to_string() + &wr("First, the wick.") + "</w:p>",
        wp("", &wr("Then she began to read, and did not stop until morning.")),
        wp("", &wr("The second scene starts here.")),
    ]
    .concat();
    let path = d.join("awkward chapter.docx");
    std::fs::write(&path, docx(&body)).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut pv = import::preview(&path).unwrap();
    let flags: Vec<&Flag> = pv.flagged().into_iter().map(|(_, f)| f).collect();
    for f in [Flag::TrackedChanges, Flag::Footnote, Flag::Table, Flag::UncertainOrder, Flag::ListItem] {
        assert!(flags.contains(&&f), "missing {f:?}: {flags:?}");
    }
    assert_eq!(pv.sections.len(), 1);
    assert_eq!(pv.sections[0].spoken_heading, "Chapter Seven: Ægir's Café — 第七章", "Unicode survives import");
    assert!(pv.drafts[1].text.contains("quietly"), "tracked insertions are read as accepted");

    // Corrections in the preview: split before the last paragraph, rename, merge back, split again.
    let last = pv.drafts.len() - 1;
    pv.split_at(last, "Chapter Seven, continued").unwrap();
    pv.rename(1, "Chapter Eight").unwrap();
    assert_eq!(pv.section_range(1), last..last + 1);
    pv.merge_with_next(0).unwrap();
    assert_eq!(pv.sections.len(), 1);
    pv.split_at(last, "Chapter Eight").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "correcting the preview never touches the source");

    let mut p = Project::create(&d.join("Project"), "Untitled").unwrap();
    import::commit(&mut p, &path, &pv).unwrap();
    let names: Vec<(&str, &str)> = p.manifest.sections.iter().map(|s| (s.spoken_heading.as_str(), s.file_name.as_str())).collect();
    assert_eq!(names, vec![("Chapter Seven: Ægir's Café — 第七章", "01 Chapter Seven AEgirs Cafe -"), ("Chapter Eight", "02 Chapter Eight")]);
    let blocks = p.blocks(p.manifest.current_revision.as_ref().unwrap()).unwrap();
    assert_eq!(blocks[0].text, "Chapter Seven: Ægir's Café — 第七章", "the stored text keeps its Unicode");
}

#[test]
fn a_three_hundred_page_manuscript() {
    // About 90,000 words in 30 chapters: a 300-page novel. Deterministic, so the test is repeatable.
    let d = dir("long");
    let words = ["lamp", "river", "ledger", "night", "street", "quietly", "Marisol", "Teodor", "bridge", "rain", "window", "the", "and", "of", "she", "it", "was", "a"];
    let mut seed: u64 = 7;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut text = String::new();
    let mut total = 0;
    for ch in 1..=30 {
        text.push_str(&format!("Chapter {ch}\n\n"));
        for _ in 0..50 {
            let n = 40 + (next() % 40) as usize;
            let mut para: Vec<&str> = (0..n).map(|_| words[(next() % words.len() as u64) as usize]).collect();
            para[0] = "It";
            total += n;
            text.push_str(&para.join(" "));
            text.push_str(".\n\n");
        }
    }
    assert!(total > 80_000, "{total} words");
    let path = d.join("long novel.txt");
    std::fs::write(&path, &text).unwrap();
    let t = std::time::Instant::now();
    let pv = import::preview(&path).unwrap();
    let mut p = Project::create(&d.join("Project"), "Long").unwrap();
    import::commit(&mut p, &path, &pv).unwrap();
    let elapsed = t.elapsed();
    assert_eq!(p.manifest.sections.len(), 30);
    assert_eq!(p.manifest.sections.iter().map(|s| s.blocks.len()).sum::<usize>(), 30 * 51);
    assert!(elapsed.as_secs_f64() < 10.0, "import took {elapsed:?}");
    drop(p);
    let t = std::time::Instant::now();
    let (p, _) = Project::open(&d.join("Project")).unwrap();
    let blocks = p.blocks(p.manifest.current_revision.as_ref().unwrap()).unwrap();
    assert_eq!(blocks.len(), 30 * 51);
    println!("300-page import and save: {elapsed:?}; reopen and read: {:?}", t.elapsed());
}
