//! Revised manuscripts (checklist 3.08). A new revision is matched against the current one so that every passage
//! that is still there keeps its id, and with it the takes, notes and pickups attached to it.
//!
//! Matching, in order:
//! 1. Passages identical in both (after tidying spaces and quote marks) that occur once in each are anchors; the
//!    longest run of anchors in the same order is kept (patience matching), so a moved paragraph does not drag the
//!    rest out of place.
//! 2. Between anchors, identical passages are matched in order.
//! 3. What is left between anchors is paired by similarity (shared words): a paragraph with a word changed is the
//!    same passage, **changed**, and keeps its id.
//! 4. The rest are **added** (new ids) or **removed** (their ids stay in the old revision, with everything attached).
//!
//! Revisions are files of their own and never change, so the locked recording revision is always there to compare
//! with and to play takes against.

use super::import::Draft;
use super::model::*;
use std::collections::HashMap;

/// Passages at least this similar (Dice coefficient over words) are the same passage, changed.
pub const SAME_PASSAGE_SIMILARITY: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Changed {
    pub id: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Removed {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Changes {
    pub unchanged: usize,
    pub changed: Vec<Changed>,
    /// Ids of new passages.
    pub added: Vec<String>,
    pub removed: Vec<Removed>,
    /// Notes attached to removed passages: kept, but no longer pointing at the current text.
    pub orphaned_notes: Vec<String>,
}

fn norm(text: &str) -> String {
    super::import::tidy(text).replace(['\u{2018}', '\u{2019}'], "'").replace(['\u{201C}', '\u{201D}'], "\"").replace('\u{00A0}', " ")
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Dice similarity of two texts' word multisets.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for w in &wa {
        *counts.entry(w).or_default() += 1;
    }
    let mut shared = 0;
    for w in &wb {
        if let Some(c) = counts.get_mut(w.as_str()) {
            if *c > 0 {
                *c -= 1;
                shared += 1;
            }
        }
    }
    2.0 * shared as f64 / (wa.len() + wb.len()) as f64
}

fn same_kind(a: &BlockKind, b: &BlockKind) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Longest increasing subsequence of `xs` (indices into it), for patience matching.
fn lis(xs: &[usize]) -> Vec<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; xs.len()];
    for i in 0..xs.len() {
        let pos = tails.partition_point(|&t| xs[t] < xs[i]);
        if pos > 0 {
            prev[i] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut out = Vec::new();
    let mut k = tails.last().copied().unwrap_or(usize::MAX);
    while k != usize::MAX {
        out.push(k);
        k = prev[k];
    }
    out.reverse();
    out
}

/// Matches identical passages in order within one stretch (old[o0..o1], new[n0..n1]).
fn match_exact(old: &[String], new: &[String], o: std::ops::Range<usize>, n: std::ops::Range<usize>, pairs: &mut Vec<(usize, usize)>) {
    let (lo, ln) = (o.len(), n.len());
    if lo == 0 || ln == 0 {
        return;
    }
    if lo * ln <= 4_000_000 {
        // Ordinary longest common subsequence.
        let mut dp = vec![0u16; (lo + 1) * (ln + 1)];
        let at = |i: usize, j: usize| i * (ln + 1) + j;
        for i in (0..lo).rev() {
            for j in (0..ln).rev() {
                dp[at(i, j)] = if old[o.start + i] == new[n.start + j] { dp[at(i + 1, j + 1)] + 1 } else { dp[at(i + 1, j)].max(dp[at(i, j + 1)]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < lo && j < ln {
            if old[o.start + i] == new[n.start + j] {
                pairs.push((o.start + i, n.start + j));
                i += 1;
                j += 1;
            } else if dp[at(i + 1, j)] >= dp[at(i, j + 1)] {
                i += 1;
            } else {
                j += 1;
            }
        }
    } else {
        // Too large for a full table: match greedily in order.
        let mut j = n.start;
        for i in o {
            if let Some(k) = (j..n.end).find(|&k| new[k] == old[i]) {
                pairs.push((i, k));
                j = k + 1;
            }
        }
    }
}

/// Gives the new drafts ids, reusing the old revision's for the same passages, and says what changed.
pub fn carry_over(old: &[Block], drafts: &[Draft], m: &mut Manifest) -> (Vec<Block>, Changes) {
    let on: Vec<String> = old.iter().map(|b| norm(&b.text)).collect();
    let nn: Vec<String> = drafts.iter().map(|d| norm(&d.text)).collect();

    // 1. Anchors: texts that occur exactly once on each side, in the longest common order.
    let mut count_o: HashMap<&str, (usize, usize)> = HashMap::new();
    for (i, t) in on.iter().enumerate() {
        let e = count_o.entry(t.as_str()).or_insert((0, i));
        e.0 += 1;
    }
    let mut count_n: HashMap<&str, (usize, usize)> = HashMap::new();
    for (j, t) in nn.iter().enumerate() {
        let e = count_n.entry(t.as_str()).or_insert((0, j));
        e.0 += 1;
    }
    let mut candidates: Vec<(usize, usize)> = count_n
        .iter()
        .filter(|(t, (c, _))| *c == 1 && !t.is_empty() && count_o.get(*t).is_some_and(|(co, _)| *co == 1))
        .map(|(t, (_, j))| (count_o[t].1, *j))
        .collect();
    candidates.sort_by_key(|&(_, j)| j);
    let olds: Vec<usize> = candidates.iter().map(|&(i, _)| i).collect();
    let anchors: Vec<(usize, usize)> = lis(&olds).into_iter().map(|k| candidates[k]).collect();

    // 2. Identical passages between anchors.
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut prev = (0usize, 0usize);
    for &(i, j) in anchors.iter().chain(std::iter::once(&(on.len(), nn.len()))) {
        match_exact(&on, &nn, prev.0..i, prev.1..j, &mut pairs);
        if i < on.len() && j < nn.len() {
            pairs.push((i, j));
        }
        prev = (i + 1, j + 1);
    }
    pairs.sort_unstable();

    // 3. Changed passages: pair what is left between matched passages by similarity.
    let mut new_of_old: Vec<Option<usize>> = vec![None; on.len()];
    let mut old_of_new: Vec<Option<usize>> = vec![None; nn.len()];
    for &(i, j) in &pairs {
        new_of_old[i] = Some(j);
        old_of_new[j] = Some(i);
    }
    let mut changed_pairs: Vec<(usize, usize)> = Vec::new();
    let bounds: Vec<(usize, usize)> = std::iter::once((usize::MAX, usize::MAX)).chain(pairs.iter().copied()).chain(std::iter::once((on.len(), nn.len()))).collect();
    for w in bounds.windows(2) {
        let (o0, n0) = (w[0].0.wrapping_add(1), w[0].1.wrapping_add(1));
        let (o1, n1) = w[1];
        let mut next_old = o0;
        for j in n0..n1 {
            let best = (next_old..o1)
                .filter(|&i| new_of_old[i].is_none() && same_kind(&old[i].kind, &drafts[j].kind))
                .map(|i| (i, similarity(&old[i].text, &drafts[j].text)))
                .filter(|&(_, s)| s >= SAME_PASSAGE_SIMILARITY)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best {
                new_of_old[i] = Some(j);
                old_of_new[j] = Some(i);
                changed_pairs.push((i, j));
                next_old = i + 1;
            }
        }
    }

    // 4. Build the new blocks and the report.
    let mut changes = Changes::default();
    let mut blocks = Vec::with_capacity(drafts.len());
    for (j, d) in drafts.iter().enumerate() {
        let id = match old_of_new[j] {
            Some(i) => {
                if on[i] == nn[j] {
                    changes.unchanged += 1;
                } else {
                    changes.changed.push(Changed { id: old[i].id.clone(), before: old[i].text.clone(), after: d.text.clone() });
                }
                old[i].id.clone()
            }
            None => {
                let id = m.new_id("b");
                changes.added.push(id.clone());
                id
            }
        };
        blocks.push(Block { id, kind: d.kind.clone(), text: d.text.clone(), flags: d.flags.clone(), origin: d.origin.clone() });
    }
    for (i, b) in old.iter().enumerate() {
        if new_of_old[i].is_none() {
            changes.removed.push(Removed { id: b.id.clone(), text: b.text.clone() });
        }
    }
    let _ = changed_pairs;
    (blocks, changes)
}

/// Updates the outline for a new revision: removed passages leave their sections, added ones join the section of the
/// passage before them, and everything else stays where it was. Notes on removed passages are kept and reported.
pub fn update_sections(m: &mut Manifest, blocks: &[Block], changes: &Changes) {
    let present: std::collections::HashSet<&str> = blocks.iter().map(|b| b.id.as_str()).collect();
    for s in m.sections.iter_mut() {
        s.blocks.retain(|b| present.contains(b.as_str()));
    }
    let added: std::collections::HashSet<&str> = changes.added.iter().map(String::as_str).collect();
    let mut last_placed: Option<(usize, usize)> = None; // (section index, position in it)
    for b in blocks {
        if added.contains(b.id.as_str()) {
            match last_placed {
                Some((si, pos)) => {
                    m.sections[si].blocks.insert(pos + 1, b.id.clone());
                    last_placed = Some((si, pos + 1));
                }
                None => {
                    if let Some(first) = m.sections.first_mut() {
                        first.blocks.insert(0, b.id.clone());
                        last_placed = Some((0, 0));
                    }
                }
            }
        } else if let Some((si, pos)) = m.sections.iter().enumerate().find_map(|(si, s)| s.blocks.iter().position(|x| x == &b.id).map(|p| (si, p))) {
            last_placed = Some((si, pos));
        }
    }
    let removed: std::collections::HashSet<&str> = changes.removed.iter().map(|r| r.id.as_str()).collect();
    if let Some(r) = m.reading.clone() {
        if removed.contains(r.block.as_str()) {
            m.reading = m.section(&r.section).and_then(|s| s.blocks.first()).map(|b| ReadingPosition { section: r.section.clone(), block: b.clone(), offset: 0 });
        }
    }
    let _ = changes.orphaned_notes.len();
}

/// Notes whose passage is not in the current text.
pub fn orphaned_notes(m: &Manifest) -> Vec<String> {
    let present: std::collections::HashSet<&str> = m.sections.iter().flat_map(|s| s.blocks.iter().map(String::as_str)).collect();
    m.notes.iter().filter(|n| matches!(&n.applies_to, NoteTarget::Block(b) if !present.contains(b.as_str()))).map(|n| n.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(m: &mut Manifest, texts: &[&str]) -> Vec<Block> {
        texts.iter().map(|t| Block { id: m.new_id("b"), kind: BlockKind::Paragraph, text: t.to_string(), flags: vec![], origin: None }).collect()
    }
    fn drafts(texts: &[&str]) -> Vec<Draft> {
        texts.iter().map(|t| Draft::paragraph(*t)).collect()
    }

    #[test]
    fn unchanged_changed_added_removed() {
        let mut m = Manifest::new("p".into(), "t", "now");
        let old = blocks(&mut m, &[
            "The ledger arrived on a Tuesday.",
            "There was no return address.",
            "Forty-one lamps.",
            "She set the parcel on the table.",
            "Teodor was sweeping the step.",
        ]);
        let new = drafts(&[
            "The ledger arrived on a Tuesday.",
            "Forty-two lamps, every night.",     // changed (forty-one -> forty-two, words added): kept? similarity check below
            "She set the parcel on the kitchen table.", // changed
            "A brand new paragraph about the river.",  // added
            "Teodor was sweeping the step.",
        ]);
        let (b, c) = carry_over(&old, &new, &mut m);
        assert_eq!(b[0].id, old[0].id);
        assert_eq!(b[4].id, old[4].id);
        assert_eq!(b[2].id, old[3].id, "a word added: the same passage, changed");
        assert_eq!(c.unchanged, 2);
        assert!(c.changed.iter().any(|x| x.id == old[3].id && x.after.contains("kitchen")));
        assert!(c.added.contains(&b[3].id));
        assert!(c.removed.iter().any(|r| r.id == old[1].id), "the removed paragraph is reported");
        // Ids are new and never reused.
        assert!(!old.iter().any(|o| o.id == b[3].id));
    }

    #[test]
    fn a_moved_paragraph_does_not_disturb_the_rest() {
        let mut m = Manifest::new("p".into(), "t", "now");
        let old = blocks(&mut m, &["A one.", "B two.", "C three.", "D four.", "E five."]);
        let new = drafts(&["A one.", "C three.", "D four.", "B two.", "E five."]);
        let (b, c) = carry_over(&old, &new, &mut m);
        assert_eq!(b[0].id, old[0].id);
        assert_eq!(b[1].id, old[2].id);
        assert_eq!(b[2].id, old[3].id);
        assert_eq!(b[4].id, old[4].id);
        assert_eq!(c.unchanged, 4);
        assert_eq!((c.added.len(), c.removed.len()), (1, 1), "the moved paragraph reads as removed and added");
    }

    #[test]
    fn quote_marks_and_spacing_do_not_count_as_changes() {
        let mut m = Manifest::new("p".into(), "t", "now");
        let old = blocks(&mut m, &["\u{201C}So it found you,\u{201D} he said."]);
        let (b, c) = carry_over(&old, &drafts(&["\"So it found  you,\" he said."]), &mut m);
        assert_eq!((b[0].id.as_str(), c.unchanged), (old[0].id.as_str(), 1));
    }

    #[test]
    fn sections_follow_the_new_revision() {
        let mut m = Manifest::new("p".into(), "t", "now");
        let old = blocks(&mut m, &["H1", "p1", "p2", "H2", "p3"]);
        for (h, ids) in [("One", vec![0, 1, 2]), ("Two", vec![3, 4])] {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: h.into(), retail_title: h.into(), file_name: String::new(), file_name_set: false, blocks: ids.into_iter().map(|i: usize| old[i].id.clone()).collect() });
        }
        m.reading = Some(ReadingPosition { section: m.sections[0].id.clone(), block: old[2].id.clone(), offset: 3 });
        m.notes.push(Note { id: "n-1".into(), kind: NoteKind::General, applies_to: NoteTarget::Block(old[2].id.clone()), text: "x".into(), reference: None, link: None });
        let (b, c) = carry_over(&old, &drafts(&["H1", "p1", "new after p1", "H2", "p3"]), &mut m);
        update_sections(&mut m, &b, &c);
        assert_eq!(m.sections[0].blocks, vec![old[0].id.clone(), old[1].id.clone(), b[2].id.clone()]);
        assert_eq!(m.sections[1].blocks, vec![old[3].id.clone(), old[4].id.clone()]);
        assert_eq!(m.reading.as_ref().unwrap().block, old[0].id, "reading moves to the section start when its passage goes");
        assert_eq!(orphaned_notes(&m), vec!["n-1".to_string()]);
    }
}
