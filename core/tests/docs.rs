//! docs/checks.md is generated from the built-in profile, so the documentation cannot drift from the rules.
//! Run with UPDATE_DOCS=1 to rewrite it: `UPDATE_DOCS=1 cargo test -p narrate-core --test docs`.

use narrate_core::profile::{CheckKind, Comparator, Profile, Scope, Severity};
use std::fmt::Write;

fn render() -> String {
    let p = Profile::acx();
    let mut s = String::new();
    let _ = writeln!(s, "# The checks\n");
    let _ = writeln!(s, "Generated from `core/profiles/acx.json` by `core/tests/docs.rs`; do not edit by hand.\n");
    let _ = writeln!(s, "Profile **{}**, version `{}`, measurement version `{}`. Sources, checked on the dates given:\n", p.name, p.version, p.measurement_version);
    for src in &p.sources {
        let _ = writeln!(s, "- [{}]({}) (checked {})", src.title, src.url, src.verified);
    }
    let _ = writeln!(s, "\nEvery result is one of: **pass**, **fail**, **warning**, **review required** (a person must listen or decide), or **not applicable**. A check that needs listening is never shown as a pass. A report with any review left is never an unconditional pass.\n");
    let _ = writeln!(s, "How things are measured is in [measurement.md](measurement.md).\n");
    for (scope, heading) in [(Scope::File, "Each file"), (Scope::Book, "The book as a whole")] {
        let _ = writeln!(s, "## {heading}\n");
        for r in p.rules.iter().filter(|r| r.scope == scope) {
            let _ = writeln!(s, "### {} (`{}`)\n", r.title, r.id);
            let _ = writeln!(s, "{}\n", r.requirement);
            let limit = match &r.comparator {
                Comparator::None => None,
                Comparator::Equals { value } => Some(format!("equals {value}")),
                Comparator::AtMost { value } => Some(format!("at most {value}")),
                Comparator::AtLeast { value } => Some(format!("at least {value}")),
                Comparator::Between { min, max } => Some(format!("between {min} and {max}")),
                Comparator::Spacing { recommended_min, max } => Some(format!("{recommended_min} or more recommended (below: warning); more than {max}: fail")),
            };
            let kind = match r.check {
                CheckKind::Machine => "measured",
                CheckKind::Listening => "listening (always review required)",
            };
            let sev = match r.severity {
                Severity::Fail => "fail",
                Severity::Warning => "warning",
            };
            let _ = writeln!(s, "- Check: {kind}; method `{}`{}", r.method, r.units.as_ref().map(|u| format!("; units {u}")).unwrap_or_default());
            if let Some(l) = limit {
                let _ = writeln!(s, "- Limit: {l}");
            }
            let _ = writeln!(s, "- Outside the limit: {sev}");
            match (&r.source.url, &r.source.verified) {
                (Some(u), Some(v)) => {
                    let _ = writeln!(s, "- Source: [{u}]({u}), checked {v}: \"{}\"", r.source.quote);
                }
                _ => {
                    let _ = writeln!(s, "- Source: {}", r.source.quote);
                }
            }
            let _ = writeln!(s, "- What to do: {}\n", r.guidance);
        }
    }
    if let Some(c) = &p.cover {
        let _ = writeln!(s, "## The cover picture\n");
        let _ = writeln!(s, "Read from the picture's own bytes when one is added to the project (checklist 7.09).\n");
        let _ = writeln!(s, "- Format: {}", c.formats.join(", ").to_uppercase());
        let _ = writeln!(s, "- Size: at least {0} × {0} pixels{1}", c.min_pixels, if c.square { ", square" } else { "" });
        if c.rgb_24bit {
            let _ = writeln!(s, "- Colour: RGB of at least 24 bits (not CMYK or greyscale); a warning if it has transparency");
        }
        if let Some(d) = c.min_dpi {
            let _ = writeln!(s, "- Resolution: at least {d} dpi; a warning if the file does not say");
        }
        let _ = writeln!(s, "- File: at most {} MB", c.max_megabytes);
        let sev = match c.severity {
            Severity::Fail => "fail",
            Severity::Warning => "warning",
        };
        let _ = writeln!(s, "- Outside a requirement: {sev}");
        match (&c.source.url, &c.source.verified) {
            (Some(u), Some(v)) => {
                let _ = writeln!(s, "- Source: [{u}]({u}), checked {v}: \"{}\"", c.source.quote);
            }
            (Some(u), None) => {
                let _ = writeln!(s, "- Source: [{u}]({u}), not yet confirmed by reading the page: \"{}\"", c.source.quote);
            }
            _ => {
                let _ = writeln!(s, "- Source: {}", c.source.quote);
            }
        }
        for l in &c.look {
            let _ = writeln!(s, "- A person looks: {l} (always review required)");
        }
        let _ = writeln!(s);
    }
    s
}

#[test]
fn checks_md_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/checks.md");
    let want = render();
    if std::env::var("UPDATE_DOCS").is_ok() {
        std::fs::write(&path, &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(have == want, "docs/checks.md is out of date: run `UPDATE_DOCS=1 cargo test -p narrate-core --test docs`");
}
