//! [`plan_move`]: guards, simulation of every link after the move, reread of
//! the notes to rewrite, canvases. Writes nothing.

use super::rewrite::{decide, Decision, LinkCase};
use super::{
    Edit, MoveRequest, MoveWarning, Plan, WarningKind, MAX_CANVASES, MAX_CANVAS_BYTES, MAX_EDITED_NOTES,
    MAX_MOVED_FILES, MAX_REWRITTEN_LINKS,
};
use crate::error::{ApiError, ErrorCode, ErrorKind, Result};
use crate::files::read_file;
use crate::fsops::{content_hash, EntryKind, SourceUse, VaultGuard};
use crate::paths::{fnv1a64, path_key};
use crate::tags::{link_spans, percent_decode, quote_around, LinkResolver, LinkSnapshot, TagIndex};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub(super) fn not_ready(why: impl Into<String>) -> ApiError {
    ApiError::conflict(why).with_code(ErrorCode::IndexNotReady)
}

fn too_many(why: String) -> ApiError {
    ApiError::invalid(why).with_code(ErrorCode::TooMany)
}

static PLAN_COUNTER: AtomicU64 = AtomicU64::new(0);

fn new_plan_id(now_ms: u64) -> String {
    let n = PLAN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let seed = format!("{}-{now_ms}-{nanos}-{n}", std::process::id());
    format!("{:016x}{n:04x}", fnv1a64(seed.as_bytes()))
}

/// `rel` after a move of `from` to `to` (all relative to the root).
fn map_rel(rel: &str, from: &str, to: &str) -> Option<String> {
    if rel == from {
        return Some(to.to_string());
    }
    let rest = rel.strip_prefix(from)?.strip_prefix('/')?;
    Some(format!("{to}/{rest}"))
}

/// A link of a note whose text may have to change.
struct Pending {
    link: usize,
    resolved_before: usize,
    expected: usize,
    target_moved: bool,
    source_moved: bool,
    unchanged_ok: bool,
}

/// Plans the rename or the move of `req.source`, with the rewrite of the
/// links that point to what moves. Reads the notes it would rewrite and the
/// canvases of the vault; writes nothing, in the vault or elsewhere.
///
/// `guard` is the guard of the open vault, built from a listing (not a
/// snapshot). The index must hold that vault and match the listing; the
/// caller checks that it is reconciled (`docs/specs/link-update.md`, "Index
/// reconciled"), this function only refuses an index that is reconciling.
///
/// Errors: `invalid` (`invalid_name`, `protected`, `invalid_target`,
/// `too_many`), `conflict` (`exists`, `index_not_ready`), `not_found`, `io`,
/// and `invalid` (`too_large`) for a note to rewrite beyond the reading limit.
pub fn plan_move(index: &TagIndex, guard: &VaultGuard, req: &MoveRequest) -> Result<Plan> {
    // 1. Guards.
    let source = guard.source(&req.source, SourceUse::Move)?;
    let parent = guard.folder(&req.dest_parent)?;
    let dest = guard.destination(&source, &parent, &req.name)?;
    let source_rel = source.rel().to_string();
    let dest_rel = if parent.rel().is_empty() { req.name.clone() } else { format!("{}/{}", parent.rel(), req.name) };

    // The index must be that of this vault, quiet, and list the same files.
    if index.is_reconciling() {
        return Err(not_ready("the index is being reconciled"));
    }
    let snapshot = index.link_snapshot().ok_or_else(|| not_ready("no vault in the index"))?;
    if path_key(&snapshot.root) != path_key(guard.root()) {
        return Err(not_ready("the index holds another vault"));
    }
    check_same_files(&snapshot, guard)?;

    // 2. The files after the move.
    let notes = &snapshot.notes;
    let before: Vec<&str> =
        notes.iter().map(|n| n.rel.as_str()).chain(snapshot.others.iter().map(String::as_str)).collect();
    let mut moved_flags = vec![false; before.len()];
    let after: Vec<String> = before
        .iter()
        .enumerate()
        .map(|(i, rel)| match map_rel(rel, &source_rel, &dest_rel) {
            Some(new) => {
                moved_flags[i] = true;
                new
            }
            None => rel.to_string(),
        })
        .collect();
    let moved_count = moved_flags.iter().filter(|m| **m).count();
    if moved_count > MAX_MOVED_FILES {
        return Err(too_many(format!("{moved_count} files would move (at most {MAX_MOVED_FILES})")));
    }
    let resolver_before = LinkResolver::new(before.iter().copied());
    let resolver_after = LinkResolver::new(after.iter().map(String::as_str));

    // 3. Simulation over every link of the index.
    let mut pending: BTreeMap<usize, Vec<Pending>> = BTreeMap::new();
    let mut now_resolved: BTreeMap<usize, usize> = BTreeMap::new();
    // A case-only rename changes no resolution (it ignores case): nothing to
    // simulate, nothing to rewrite or report.
    let simulated = if dest.case_only { &notes[..0] } else { &notes[..] };
    for (n, note) in simulated.iter().enumerate() {
        let (s_before, s_after) = (note.rel.as_str(), after[n].as_str());
        let source_moved = moved_flags[n];
        for (l, link) in note.links.iter().enumerate() {
            let was = resolver_before.resolve_index(s_before, &link.target);
            let will = resolver_after.resolve_index(s_after, &link.target);
            match was {
                Some(t) => {
                    let target_moved = moved_flags[t];
                    let unchanged_ok = will == Some(t);
                    if target_moved || source_moved || !unchanged_ok {
                        pending.entry(n).or_default().push(Pending {
                            link: l,
                            resolved_before: t,
                            expected: t,
                            target_moved,
                            source_moved,
                            unchanged_ok,
                        });
                    }
                }
                None if will.is_some() => *now_resolved.entry(n).or_default() += 1,
                None => {}
            }
        }
    }

    // A first decision from the targets the index holds; only the notes
    // where a link may change are read.
    let mut to_read: Vec<usize> = Vec::new();
    let (mut links_to_rewrite, mut notes_to_rewrite) = (0usize, 0usize);
    for (&n, links) in &pending {
        let note = &notes[n];
        let mut rewrites = 0;
        let mut read = false;
        for p in links {
            let target = note.links[p.link].target.as_str();
            let case = LinkCase {
                markdown: note.links[p.link].markdown,
                target,
                written: target,
                angle: false,
                frontmatter_quote: None,
                source_before: &note.rel,
                source_after: &after[n],
                resolved_before: before[p.resolved_before],
                expected: p.expected,
                expected_rel: &after[p.expected],
                target_moved: p.target_moved,
                source_moved: p.source_moved,
                unchanged_ok: p.unchanged_ok,
            };
            match decide(&case, &resolver_after) {
                Decision::Keep => {}
                Decision::Rewrite(_) => {
                    rewrites += 1;
                    read = true;
                }
                Decision::NotRewritable => read = true,
            }
        }
        if read {
            to_read.push(n);
        }
        if rewrites > 0 {
            notes_to_rewrite += 1;
            links_to_rewrite += rewrites;
        }
    }
    check_caps(notes_to_rewrite, links_to_rewrite)?;

    // 4. Read each note concerned; decide again on the text as written.
    let mut edits = Vec::new();
    let mut not_rewritable: BTreeMap<usize, usize> = BTreeMap::new();
    for n in to_read {
        let note = &notes[n];
        let links = &pending[&n];
        let file = read_file(std::path::Path::new(&note.path)).map_err(|e| match e.kind {
            ErrorKind::NotFound => not_ready(format!("{} is no longer there", note.path)),
            _ => e,
        })?;
        if note.meta != Some((file.size, file.mtime_ms)) {
            return Err(not_ready(format!("{} changed since it was indexed", note.path)));
        }
        let spans = link_spans(&file.text);
        let same = spans.len() == note.links.len()
            && spans.iter().zip(&note.links).all(|(s, l)| {
                s.target == l.target
                    && s.markdown == l.markdown
                    && (s.kind == crate::tags::LinkKind::Embed) == l.embed
                    && s.line == l.line
                    && s.col == l.col
            });
        if !same {
            return Err(not_ready(format!("the links of {} differ from the index", note.path)));
        }
        let text = file.text.as_str();
        let mut replacements: Vec<(usize, usize, String)> = Vec::new();
        let mut expected_of: HashMap<usize, usize> = HashMap::new();
        let mut refused = 0;
        for p in links {
            let span = &spans[p.link];
            let written = &text[span.path.clone()];
            let stored_again = if span.markdown { percent_decode(written).trim().to_string() } else { written.to_string() };
            if stored_again != span.target {
                return Err(not_ready(format!("a link of {} is not where the index says", note.path)));
            }
            let frontmatter_quote = span.frontmatter.then(|| {
                let line_start = text[..span.path.start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
                let line_end = text[span.path.end..].find(['\n', '\r']).map_or(text.len(), |i| span.path.end + i);
                quote_around(&text[line_start..line_end], span.path.start - line_start)
            });
            let case = LinkCase {
                markdown: span.markdown,
                target: &span.target,
                written,
                angle: span.angle,
                frontmatter_quote,
                source_before: &note.rel,
                source_after: &after[n],
                resolved_before: before[p.resolved_before],
                expected: p.expected,
                expected_rel: &after[p.expected],
                target_moved: p.target_moved,
                source_moved: p.source_moved,
                unchanged_ok: p.unchanged_ok,
            };
            match decide(&case, &resolver_after) {
                Decision::Keep => {}
                Decision::Rewrite(new) => {
                    expected_of.insert(p.link, p.expected);
                    replacements.push((span.path.start, span.path.end, new));
                }
                Decision::NotRewritable => refused += 1,
            }
        }
        replacements.sort_by_key(|r| r.0);
        if !replacements.is_empty()
            && !rewrite_reads_back(text, &spans, &replacements, &expected_of, &after[n], &resolver_after)
        {
            // Not sure the new text says what it should: the note stays as
            // it is and its links are reported.
            refused += replacements.len();
            replacements.clear();
        }
        if refused > 0 {
            not_rewritable.insert(n, refused);
        }
        if !replacements.is_empty() {
            edits.push(Edit {
                path_before: PathBuf::from(&note.path),
                path_after: guard.abs(&after[n]),
                before: content_hash(text.as_bytes()),
                mtime_ms: file.mtime_ms,
                replacements,
            });
        }
    }
    let links_total: usize = edits.iter().map(|e| e.replacements.len()).sum();
    check_caps(edits.len(), links_total)?;

    // Warnings, in a stable order: by kind, then by path.
    let mut warnings = Vec::new();
    for (n, count) in not_rewritable {
        warnings.push(MoveWarning {
            kind: WarningKind::NotRewritable,
            path: Some(PathBuf::from(&notes[n].path)),
            count,
        });
    }
    for (n, count) in now_resolved {
        warnings.push(MoveWarning { kind: WarningKind::NowResolved, path: Some(PathBuf::from(&notes[n].path)), count });
    }

    // 5. Canvases (warnings only).
    let moved_lower: HashSet<String> =
        before.iter().zip(&moved_flags).filter(|(_, m)| **m).map(|(rel, _)| rel.to_lowercase()).collect();
    warnings.extend(canvas_warnings(guard, &moved_lower));
    warnings.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.path.cmp(&b.path)));

    let moved = before
        .iter()
        .zip(&after)
        .zip(&moved_flags)
        .filter(|(_, m)| **m)
        .map(|((b, a), _)| (guard.abs(b), guard.abs(a)))
        .collect();
    let created_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    Ok(Plan {
        id: new_plan_id(created_ms),
        vault: guard.root().to_string(),
        source: source.path().to_path_buf(),
        dest: dest.path,
        dest_parent: req.dest_parent.clone(),
        name: req.name.clone(),
        source_rel,
        dest_rel,
        is_dir: source.kind() == EntryKind::Folder,
        case_only: dest.case_only,
        moved,
        edits,
        warnings,
        links_generation: snapshot.generation,
        created: Instant::now(),
        created_ms,
    })
}

fn check_caps(notes: usize, links: usize) -> Result<()> {
    if notes > MAX_EDITED_NOTES {
        return Err(too_many(format!("{notes} notes would be rewritten (at most {MAX_EDITED_NOTES})")));
    }
    if links > MAX_REWRITTEN_LINKS {
        return Err(too_many(format!("{links} links would be rewritten (at most {MAX_REWRITTEN_LINKS})")));
    }
    Ok(())
}

/// The index lists exactly the files of the listing behind the guard.
pub(super) fn check_same_files(snapshot: &LinkSnapshot, guard: &VaultGuard) -> Result<()> {
    let indexed: HashSet<&str> =
        snapshot.notes.iter().map(|n| n.rel.as_str()).chain(snapshot.others.iter().map(String::as_str)).collect();
    let listed: HashSet<&str> = guard.listed_files().collect();
    if indexed != listed {
        return Err(not_ready("the index does not list the files of the tree"));
    }
    Ok(())
}

/// `text` with the replacements applied (sorted, not overlapping, on
/// character boundaries), or `None`.
pub(super) fn apply_replacements(text: &str, replacements: &[(usize, usize, String)]) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (start, end, new) in replacements {
        if *start < at || start > end || *end > text.len() || !text.is_char_boundary(*start) || !text.is_char_boundary(*end)
        {
            return None;
        }
        out.push_str(&text[at..*start]);
        out.push_str(new);
        at = *end;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// The simulated guarantee on the new text itself: rescanned, it has the same
/// links in the same order; each rewritten one resolves (from the note's
/// place after the move) to its expected file, the others are as before.
fn rewrite_reads_back(
    text: &str,
    spans: &[crate::tags::LinkSpan],
    replacements: &[(usize, usize, String)],
    expected_of: &HashMap<usize, usize>,
    source_after: &str,
    after: &LinkResolver,
) -> bool {
    let Some(new_text) = apply_replacements(text, replacements) else { return false };
    let new_spans = link_spans(&new_text);
    if new_spans.len() != spans.len() {
        return false;
    }
    spans.iter().zip(&new_spans).enumerate().all(|(i, (old, new))| {
        if old.markdown != new.markdown
            || old.kind != new.kind
            || old.frontmatter != new.frontmatter
            || old.heading != new.heading
        {
            return false;
        }
        match expected_of.get(&i) {
            Some(&expected) => after.resolve_index(source_after, &new.target) == Some(expected),
            None => old.target == new.target,
        }
    })
}

/// `canvas` warnings for the canvases that reference a moved file, and one
/// `canvas_unchecked` warning for those that could not be checked.
fn canvas_warnings(guard: &VaultGuard, moved_lower: &HashSet<String>) -> Vec<MoveWarning> {
    let mut canvases: Vec<&str> = guard
        .listed_files()
        .filter(|rel| {
            let b = rel.as_bytes();
            b.len() > 7 && b[b.len() - 7..].eq_ignore_ascii_case(b".canvas")
        })
        .collect();
    canvases.sort_unstable();
    let mut out = Vec::new();
    let mut unchecked = canvases.len().saturating_sub(MAX_CANVASES);
    for rel in canvases.into_iter().take(MAX_CANVASES) {
        let path = guard.abs(rel);
        let read = fs::symlink_metadata(&path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_CANVAS_BYTES)
            .and_then(|_| fs::read(&path).ok())
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        let Some(json) = read else {
            unchecked += 1;
            continue;
        };
        let count = json
            .get("nodes")
            .and_then(|n| n.as_array())
            .map_or(0, |nodes| {
                nodes
                    .iter()
                    .filter_map(|node| node.get("file").and_then(|f| f.as_str()))
                    .filter(|file| moved_lower.contains(&file.to_lowercase()))
                    .count()
            });
        if count > 0 {
            out.push(MoveWarning { kind: WarningKind::Canvas, path: Some(path), count });
        }
    }
    if unchecked > 0 {
        out.push(MoveWarning { kind: WarningKind::CanvasUnchecked, path: None, count: unchecked });
    }
    out
}
