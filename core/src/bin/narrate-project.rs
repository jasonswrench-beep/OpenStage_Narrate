//! narrate-project: book projects from the command line, until the window has them (checklist phase 03).

use narrate_core::project::import::{self, Preview};
use narrate_core::project::*;
use std::path::PathBuf;

const HELP: &str = "\
narrate-project: OpenStage Narrate book projects

  narrate-project new FOLDER [TITLE]        Make a new project in an empty or new folder
  narrate-project preview MANUSCRIPT        Show how a manuscript would be read (writes nothing)
  narrate-project import FOLDER MANUSCRIPT  Import it: the first time builds the outline; later, a revision
  narrate-project show FOLDER               The project: details, outline, notes, reading position, revisions
  narrate-project lock FOLDER               Lock the current revision as the text to record against

Manuscripts: plain text (.txt), Markdown (.md), Word (.docx) or EPUB (.epub). They are only read.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("new") if args.len() >= 2 => new(&args[1], args.get(2).map(String::as_str).unwrap_or("Untitled")),
        Some("preview") if args.len() == 2 => import::preview(&PathBuf::from(&args[1])).map(|p| print_preview(&p)),
        Some("import") if args.len() == 3 => import_into(&args[1], &args[2]),
        Some("show") if args.len() == 2 => show(&args[1]),
        Some("lock") if args.len() == 2 => lock(&args[1]),
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = r {
        eprintln!("narrate-project: {e}");
        std::process::exit(1);
    }
}

fn new(folder: &str, title: &str) -> Result<(), String> {
    let p = Project::create(&PathBuf::from(folder), title)?;
    println!("Made the project \"{}\" in {}", p.manifest.title, p.root().display());
    Ok(())
}

fn flag_words(f: &Flag) -> &'static str {
    match f {
        Flag::TrackedChanges => "tracked changes",
        Flag::Footnote => "footnote",
        Flag::Comment => "comment",
        Flag::Table => "table",
        Flag::Image => "picture",
        Flag::UncertainOrder => "reading order uncertain",
        Flag::ListItem => "list item",
        Flag::AddedHeading => "heading added from the table of contents",
    }
}

fn print_preview(p: &Preview) {
    println!("{} ({:?}), {} passage(s)", p.original_name, p.kind, p.drafts.len());
    if let Some(t) = &p.title {
        println!("Title: {t}");
    }
    for n in &p.notices {
        println!("Note: {n}");
    }
    println!("\nProposed sections:");
    for (i, s) in p.sections.iter().enumerate() {
        let r = p.section_range(i);
        let words: usize = p.drafts[r.clone()].iter().map(|d| d.text.split_whitespace().count()).sum();
        println!("  {:>2}. {} ({:?}): {} passage(s), {} words", i + 1, s.spoken_heading, s.role, r.len(), words);
    }
    let flagged = p.flagged();
    if !flagged.is_empty() {
        println!("\nTo look at before recording:");
        for (i, f) in flagged {
            let d = &p.drafts[i];
            let excerpt: String = d.text.chars().take(70).collect();
            println!("  [{}] {}: {excerpt}", flag_words(f), d.origin.as_deref().unwrap_or(""));
        }
    }
}

fn import_into(folder: &str, manuscript: &str) -> Result<(), String> {
    let (mut p, _) = Project::open(&PathBuf::from(folder))?;
    let path = PathBuf::from(manuscript);
    let pv = import::preview(&path)?;
    print_preview(&pv);
    let c = import::commit(&mut p, &path, &pv)?;
    println!("\nImported as {}.", c.revision);
    if let Some(ch) = c.changes {
        println!("Compared with the previous revision: {} unchanged, {} changed, {} added, {} removed.", ch.unchanged, ch.changed.len(), ch.added.len(), ch.removed.len());
        for x in &ch.changed {
            println!("  changed: \"{}\"\n       now: \"{}\"", x.before, x.after);
        }
        for x in &ch.removed {
            println!("  removed: \"{}\"", x.text);
        }
    }
    Ok(())
}

fn show(folder: &str) -> Result<(), String> {
    let (p, report) = Project::open(&PathBuf::from(folder))?;
    let m = &p.manifest;
    println!("{} by {} (narrated by {})", m.title, if m.author.is_empty() { "?" } else { &m.author }, if m.narrator.is_empty() { "?" } else { &m.narrator });
    if report.replayed > 0 {
        println!("Recovered {} change(s) made after the last save.", report.replayed);
    }
    for f in &report.missing {
        println!("Missing: {f}");
    }
    for r in &m.revisions {
        let mark = if m.recording_revision.as_ref() == Some(&r.id) { " (locked, recording against this)" } else if r.locked { " (locked)" } else { "" };
        let cur = if m.current_revision.as_ref() == Some(&r.id) { " (current)" } else { "" };
        println!("Revision {}: {} imported {}{mark}{cur}", r.number, r.source.original_name, r.imported_at);
    }
    println!("\nOutline:");
    for (i, s) in m.sections.iter().enumerate() {
        println!("  {:>2}. {:<40} {:?}, {} passage(s), file \"{}\"", i + 1, s.spoken_heading, s.role, s.blocks.len(), s.file_name);
    }
    if !m.notes.is_empty() {
        println!("\nNotes:");
        for n in &m.notes {
            println!("  {:?} on {:?}: {}", n.kind, n.applies_to, n.text);
        }
    }
    if let Some(r) = &m.reading {
        println!("\nReading at {} in {}", r.block, m.section(&r.section).map(|s| s.spoken_heading.as_str()).unwrap_or("?"));
    }
    Ok(())
}

fn lock(folder: &str) -> Result<(), String> {
    let (mut p, _) = Project::open(&PathBuf::from(folder))?;
    let rev = p.manifest.current_revision.clone().ok_or("the project has no manuscript yet")?;
    p.apply(Op::LockRevision { revision: rev.clone() })?;
    p.save()?;
    println!("Locked {rev}: recordings are made against this text.");
    Ok(())
}
