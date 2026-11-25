//! Link graph: resolution of the raw links of every note against the files
//! of the vault, and the reverse index (backlinks).
//!
//! The graph is derived data: it is rebuilt in memory from the links stored
//! with each note and the list of visible files, never by reading a note.
//! Rebuilding costs one hash lookup per link, which still adds up to tens of
//! milliseconds on a large vault: it is redone only when the targets of the
//! links of a note, the set of notes or the other files changed
//! (`Inner::graph_generation`), not at every save.
//!
//! Resolution rules (CONTRACT.md, "Links"; `docs/specs/vault-index.md`,
//! "Link resolution"), the same for wikilinks and Markdown links, all
//! case-insensitive:
//! * `./x`, `../x`: relative to the folder of the note only; `/x`: from the
//!   root only;
//! * otherwise exact path from the root, then from the folder of the note,
//!   then path suffix (a bare name matches every file of that name), each
//!   step with `.md` added first; among several candidates the shortest path
//!   wins, then alphabetical order;
//! * a folder part that matches nothing leaves the link unresolved.
//!
//! The interface implements the same rule (`app/ui/src/resolve.ts`); both
//! play `app/testdata/link_resolution_cases.json`.

use super::store::Inner;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Target {
    /// A note: index into `Inner::files`.
    Note(u32),
    /// Any other visible file: index into `Inner::others`.
    Other(u32),
}

pub(super) struct Unresolved {
    /// Target as first written.
    pub target: String,
    pub count: u32,
    /// Notes containing it (file ids), at most five.
    pub sources: Vec<u32>,
}

pub(super) struct Graph {
    /// (epoch, graph generation) of the content this graph was built from.
    pub stamp: (u64, u64),
    /// Per file id, per link: what it resolves to.
    pub resolved: Vec<Vec<Option<Target>>>,
    /// Target -> (source file id, link index), self-links excluded.
    pub backlinks: HashMap<Target, Vec<(u32, u32)>>,
    /// Lowercased relative path -> target, for lookups by path.
    pub by_rel: HashMap<String, Target>,
    /// Unresolved targets, most frequent first.
    pub unresolved: Vec<Unresolved>,
    /// Total number of links.
    pub links: usize,
}

/// Resolves `.` and `..` in a `/`-separated path. `None` if it climbs above
/// the root.
pub(crate) fn clean_path(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// Resolver of link targets over any set of vault-relative, `/`-separated
/// paths (notes and attachments together). The index builds one from the
/// files of the vault; a tool can build one from a list of paths as they
/// will be after a move, and resolve the same links again.
#[derive(Debug, Clone, Default)]
pub struct LinkResolver {
    /// Paths as given.
    paths: Vec<String>,
    /// Lowercased paths, by position.
    lower: Vec<String>,
    /// Lowercased path -> position (the best one when paths differ only by
    /// case).
    by_rel: HashMap<String, u32>,
    /// Lowercased file name -> positions, best first: shortest lowercased
    /// path in bytes, then code point order of the lowercased path.
    by_name: HashMap<String, Vec<u32>>,
}

impl LinkResolver {
    /// A resolver over `paths` (relative to the vault root, `/`-separated,
    /// as a listing gives them). Empty paths are ignored.
    pub fn new<I, S>(paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let paths: Vec<String> = paths.into_iter().map(Into::into).collect();
        let lower: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
        let mut order: Vec<u32> = (0..paths.len() as u32).filter(|&i| !lower[i as usize].is_empty()).collect();
        // Best first, so that the first match of any lookup is the winner
        // (a stable sort: equal paths keep their input order).
        order.sort_by(|&a, &b| {
            let (a, b) = (&lower[a as usize], &lower[b as usize]);
            a.len().cmp(&b.len()).then_with(|| a.cmp(b))
        });
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::with_capacity(order.len());
        let mut by_rel: HashMap<String, u32> = HashMap::with_capacity(order.len());
        for &i in &order {
            let rel = &lower[i as usize];
            let name = rel.rsplit('/').next().unwrap_or(rel);
            by_name.entry(name.to_string()).or_default().push(i);
            by_rel.entry(rel.clone()).or_insert(i);
        }
        Self { paths, lower, by_rel, by_name }
    }

    /// Number of paths given.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// The path (as given) that `target`, written in the note `source_rel`,
    /// points to. `target` is the stored target: as written for a wikilink,
    /// percent-decoded for a Markdown link, without heading nor alias.
    pub fn resolve(&self, source_rel: &str, target: &str) -> Option<&str> {
        self.resolve_index(source_rel, target).map(|i| self.paths[i].as_str())
    }

    /// Like [`resolve`](Self::resolve), giving the position of the path in
    /// the input.
    pub fn resolve_index(&self, source_rel: &str, target: &str) -> Option<usize> {
        self.resolve_in(&folder_of(source_rel).to_lowercase(), target)
    }

    /// `folder`: lowercased folder of the note (`""` at the root).
    fn resolve_in(&self, folder: &str, target: &str) -> Option<usize> {
        let t = target.trim().replace('\\', "/").to_lowercase();
        if t.is_empty() {
            return None;
        }
        let relative_only = t == "." || t == ".." || t.starts_with("./") || t.starts_with("../");
        let root_only = t.starts_with('/');
        let from_root = if relative_only { None } else { clean_path(&t).filter(|p| !p.is_empty()) };
        let relative = if root_only || (folder.is_empty() && !relative_only) {
            None // at the root, the same path as `from_root`
        } else {
            clean_path(&format!("{folder}/{t}")).filter(|p| !p.is_empty())
        };
        for ext in [".md", ""] {
            for path in [&from_root, &relative].into_iter().flatten() {
                if let Some(&i) = self.by_rel.get(&format!("{path}{ext}")) {
                    return Some(i as usize);
                }
            }
        }
        if relative_only || root_only {
            return None;
        }
        let wanted = from_root?;
        [".md", ""].into_iter().find_map(|ext| self.by_suffix(&format!("{wanted}{ext}")))
    }

    /// Best path equal to `wanted` (lowercased) or ending with `/wanted`.
    fn by_suffix(&self, wanted: &str) -> Option<usize> {
        let name = wanted.rsplit('/').next().unwrap_or(wanted);
        let list = self.by_name.get(name)?;
        if !wanted.contains('/') {
            return list.first().map(|&i| i as usize);
        }
        list.iter().map(|&i| i as usize).find(|&i| {
            let rel = self.lower[i].as_str();
            rel == wanted
                || (rel.len() > wanted.len() && rel.ends_with(wanted) && rel.as_bytes()[rel.len() - wanted.len() - 1] == b'/')
        })
    }
}

/// Folder part of a relative path (`""` at the root).
fn folder_of(rel: &str) -> &str {
    rel.rfind('/').map_or("", |pos| &rel[..pos])
}

impl Graph {
    pub(super) fn build(inner: &Inner) -> Graph {
        let mut targets: Vec<Target> = Vec::with_capacity(inner.files.len() + inner.others.len());
        let mut rels: Vec<&str> = Vec::with_capacity(targets.capacity());
        for (id, file) in inner.files.iter().enumerate() {
            if file.present && !file.rel.is_empty() {
                targets.push(Target::Note(id as u32));
                rels.push(&file.rel);
            }
        }
        for (id, rel) in inner.others.iter().enumerate() {
            targets.push(Target::Other(id as u32));
            rels.push(rel);
        }
        let resolver = LinkResolver::new(rels);
        let mut resolved: Vec<Vec<Option<Target>>> = Vec::with_capacity(inner.files.len());
        let mut backlinks: HashMap<Target, Vec<(u32, u32)>> = HashMap::new();
        let mut missing: HashMap<String, usize> = HashMap::new();
        let mut unresolved: Vec<Unresolved> = Vec::new();
        let mut links = 0;
        // The same target is usually written many times from one folder:
        // resolve it once per (folder, target).
        let mut cache: HashMap<(&str, &str), Option<Target>> = HashMap::new();

        for (id, file) in inner.files.iter().enumerate() {
            let mut row = Vec::with_capacity(file.links.len());
            if file.present {
                links += file.links.len();
                let me = Target::Note(id as u32);
                let folder = folder_of(&file.rel);
                let mut folder_lower: Option<String> = None;
                for (n, link) in file.links.iter().enumerate() {
                    let target = *cache.entry((folder, link.target.as_str())).or_insert_with(|| {
                        let lower = folder_lower.get_or_insert_with(|| folder.to_lowercase());
                        resolver.resolve_in(lower, &link.target).map(|i| targets[i])
                    });
                    match target {
                        Some(t) => {
                            if t != me {
                                backlinks.entry(t).or_default().push((id as u32, n as u32));
                            }
                        }
                        None => {
                            // Grouped by the exact text, so that the target
                            // can be found again among the outgoing links.
                            let slot = *missing.entry(link.target.clone()).or_insert_with(|| {
                                unresolved.push(Unresolved { target: link.target.clone(), count: 0, sources: Vec::new() });
                                unresolved.len() - 1
                            });
                            let entry = &mut unresolved[slot];
                            entry.count += 1;
                            if entry.sources.len() < 5 && !entry.sources.contains(&(id as u32)) {
                                entry.sources.push(id as u32);
                            }
                        }
                    }
                    row.push(target);
                }
            }
            resolved.push(row);
        }
        unresolved.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.target.to_lowercase().cmp(&b.target.to_lowercase()))
                .then_with(|| a.target.cmp(&b.target))
        });
        let by_rel = resolver.by_rel.iter().map(|(rel, &i)| (rel.clone(), targets[i as usize])).collect();
        Graph { stamp: (inner.epoch, inner.graph_generation), resolved, backlinks, by_rel, unresolved, links }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_cleaning() {
        assert_eq!(clean_path("a/b/../c/./d.md").as_deref(), Some("a/c/d.md"));
        assert_eq!(clean_path("a/../b.md").as_deref(), Some("b.md"));
        assert_eq!(clean_path("/a//b/").as_deref(), Some("a/b"));
        assert_eq!(clean_path("../x.md"), None);
        assert_eq!(clean_path("a/../../x.md"), None);
    }
}
