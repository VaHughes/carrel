//! What the desk knows about a folder of documents, with no widget in sight:
//! the tree and its rows, the filter, the overview, and the wording of times
//! and places. `desk.rs` and `tree.rs` draw it, so all of this is tested
//! without a screen.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use carrel_state::{clip, scan, state};

/// One document in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub path: PathBuf,
    /// The path below the folder, for the filter and for messages.
    pub rel: String,
    pub name: String,
    pub modified: SystemTime,
    pub bytes: u64,
}

/// One folder holding documents, itself or below. Index 0 is the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub folders: Vec<usize>,
    pub docs: Vec<usize>,
    /// Documents in it and everywhere below it.
    pub total: usize,
}

/// A folder of documents as it was at one walk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub root: PathBuf,
    pub docs: Vec<Doc>,
    pub folders: Vec<Folder>,
}

/// One line of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Folder { folder: usize, depth: usize },
    Doc { doc: usize, depth: usize },
}

impl Library {
    /// Build the tree from a walk. `found` is each document's path, when it
    /// changed and how long it is, in any order; anything not below `root`
    /// is dropped.
    #[must_use]
    pub fn new(root: &Path, mut found: Vec<(PathBuf, SystemTime, u64)>) -> Self {
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut lib = Self {
            root: root.to_path_buf(),
            docs: Vec::with_capacity(found.len()),
            folders: vec![Folder {
                path: root.to_path_buf(),
                name: place_name(root),
                depth: 0,
                parent: None,
                folders: Vec::new(),
                docs: Vec::new(),
                total: 0,
            }],
        };
        let mut known: HashMap<PathBuf, usize> = HashMap::from([(root.to_path_buf(), 0)]);
        for (path, modified, bytes) in found {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let Some(name) = path.file_name() else {
                continue;
            };
            let name = clip::line(&name.to_string_lossy());
            let rel_shown = clip::line(&rel.to_string_lossy());
            let mut at = 0;
            for part in rel.parent().unwrap_or(Path::new("")).components() {
                let here = lib.folders[at].path.join(part);
                at = match known.get(&here) {
                    Some(&i) => i,
                    None => {
                        let i = lib.folders.len();
                        lib.folders.push(Folder {
                            path: here.clone(),
                            name: clip::line(&part.as_os_str().to_string_lossy()),
                            depth: lib.folders[at].depth + 1,
                            parent: Some(at),
                            folders: Vec::new(),
                            docs: Vec::new(),
                            total: 0,
                        });
                        lib.folders[at].folders.push(i);
                        known.insert(here, i);
                        i
                    }
                };
            }
            lib.folders[at].docs.push(lib.docs.len());
            let mut up = Some(at);
            while let Some(i) = up {
                lib.folders[i].total += 1;
                up = lib.folders[i].parent;
            }
            lib.docs.push(Doc {
                path,
                rel: rel_shown,
                name,
                modified,
                bytes,
            });
        }
        let names: Vec<String> = lib.folders.iter().map(|f| f.name.clone()).collect();
        for f in &mut lib.folders {
            f.folders.sort_by(|&a, &b| natural(&names[a], &names[b]));
            f.docs
                .sort_by(|&a, &b| natural(&lib.docs[a].name, &lib.docs[b].name));
        }
        lib
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// The rows under `folder`: its folders first, each followed by its own
    /// rows when `open` holds it, then its documents.
    #[must_use]
    pub fn rows_under(&self, folder: usize, open: &HashSet<PathBuf>) -> Vec<Row> {
        let mut out = Vec::new();
        // A work list, not recursion: how deep folders nest is not ours to
        // choose.
        let mut todo = vec![Row::Folder { folder, depth: 0 }];
        let base = self.folders[folder].depth;
        let mut first = true;
        while let Some(row) = todo.pop() {
            if let Row::Folder { folder: i, .. } = row {
                let f = &self.folders[i];
                if first || open.contains(&f.path) {
                    let depth = f.depth - base;
                    todo.extend(f.docs.iter().rev().map(|&doc| Row::Doc { doc, depth }));
                    todo.extend(
                        f.folders
                            .iter()
                            .rev()
                            .map(|&folder| Row::Folder { folder, depth }),
                    );
                }
            }
            if !std::mem::take(&mut first) {
                out.push(row);
            }
        }
        // Depth is absolute, so a row looks the same however it was reached.
        for row in &mut out {
            let (Row::Folder { depth, .. } | Row::Doc { depth, .. }) = row;
            *depth += base;
        }
        out
    }

    /// Which folders to show open at first: all of them when that still
    /// reads as a list, else none. The root has no row, and is never named.
    #[must_use]
    pub fn first_open(&self) -> HashSet<PathBuf> {
        if self.docs.len() + self.folders.len() <= 80 {
            self.every_folder()
        } else {
            HashSet::new()
        }
    }

    /// Every folder that has a row.
    #[must_use]
    pub fn every_folder(&self) -> HashSet<PathBuf> {
        self.folders
            .iter()
            .skip(1)
            .map(|f| f.path.clone())
            .collect()
    }

    /// The folders `folder` is inside, which must be open for it to show.
    #[must_use]
    pub fn above(&self, folder: usize) -> Vec<PathBuf> {
        std::iter::successors(self.folders.get(folder).and_then(|f| f.parent), |&i| {
            self.folders[i].parent
        })
        .filter(|&i| i != 0)
        .map(|i| self.folders[i].path.clone())
        .collect()
    }

    /// The folder at `path`, if any document is in or below it.
    #[must_use]
    pub fn folder_at(&self, path: &Path) -> Option<usize> {
        self.folders.iter().position(|f| f.path == path)
    }

    /// The documents matching every word of `query`, best first, at most
    /// `cap`: the terminal reader's fuzzy score over the path below the
    /// folder, summed over the words, which may come in any order.
    #[must_use]
    pub fn matching(&self, query: &str, cap: usize) -> Vec<usize> {
        let mut hits: Vec<(i32, usize)> = self
            .docs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let mut words = query.split_whitespace();
                let sum = words.try_fold(0i32, |sum, w| {
                    Some(sum.saturating_add(carrel_state::fuzzy::score(&d.rel, w)?))
                })?;
                Some((sum, i))
            })
            .collect();
        hits.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| {
                    self.docs[a.1]
                        .rel
                        .chars()
                        .count()
                        .cmp(&self.docs[b.1].rel.chars().count())
                })
                .then_with(|| natural(&self.docs[a.1].rel, &self.docs[b.1].rel))
        });
        hits.truncate(cap);
        hits.into_iter().map(|(_, i)| i).collect()
    }

    /// The documents changed most recently, newest first.
    #[must_use]
    pub fn newest(&self, n: usize) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.docs.len()).collect();
        all.sort_by(|&a, &b| {
            self.docs[b]
                .modified
                .cmp(&self.docs[a].modified)
                .then_with(|| a.cmp(&b))
        });
        all.truncate(n);
        all
    }

    /// The document to offer someone new here: the folder's own README or
    /// index, else whatever changed last.
    #[must_use]
    pub fn start(&self) -> Option<usize> {
        let own = |name: &str| {
            self.folders[0]
                .docs
                .iter()
                .copied()
                .find(|&i| self.docs[i].name.eq_ignore_ascii_case(name))
        };
        own("readme.md")
            .or_else(|| own("index.md"))
            .or_else(|| self.newest(1).first().copied())
    }

    #[must_use]
    pub fn overview(&self, now: SystemTime) -> Overview {
        const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
        let bytes: u64 = self.docs.iter().map(|d| d.bytes).sum();
        let mut spines: Vec<Spine> = self.folders[0]
            .folders
            .iter()
            .map(|&i| Spine {
                folder: i,
                name: self.folders[i].name.clone(),
                count: self.folders[i].total,
            })
            .collect();
        // The fullest folders are the ones worth a place; the shelf itself
        // then reads in name order, like any shelf.
        spines.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| natural(&a.name, &b.name))
        });
        // The documents in no subfolder always have theirs, at the end.
        let loose = self.folders[0].docs.len();
        let room = MAX_SPINES - usize::from(loose > 0);
        let hidden = spines.len().saturating_sub(room);
        spines.truncate(room);
        spines.sort_by(|a, b| natural(&a.name, &b.name));
        if loose > 0 {
            spines.push(Spine {
                folder: 0,
                name: "No subfolder".into(),
                count: loose,
            });
        }
        Overview {
            docs: self.docs.len(),
            folders: self.folders.len() - 1,
            changed: self
                .docs
                .iter()
                .filter(|d| now.duration_since(d.modified).map_or(true, |a| a < WEEK))
                .count(),
            // Six bytes to a word, as English prose and Markdown run.
            minutes: bytes / 6 / u64::from(carrel_state::text::READING_WPM),
            spines,
            hidden,
        }
    }
}

/// The most spines the shelf holds.
pub const MAX_SPINES: usize = 16;

/// The folder at a glance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    pub docs: usize,
    pub folders: usize,
    /// Changed in the last seven days.
    pub changed: usize,
    /// About how long all of it takes to read.
    pub minutes: u64,
    pub spines: Vec<Spine>,
    /// Top-level folders that did not fit on the shelf.
    pub hidden: usize,
}

/// One book on the shelf: a folder at the top of the library, or the
/// documents beside them (`folder` 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spine {
    pub folder: usize,
    pub name: String,
    pub count: usize,
}

/// A document opened before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub path: PathBuf,
    /// Seconds since the epoch.
    pub at: u64,
    /// How far it was read, when that is known: a document opened and left
    /// at its top has no saved place, and one that fits the window never
    /// has another.
    pub permille: Option<u16>,
    pub words: Option<u32>,
}

/// The documents opened, most recent first: those with a saved place, and
/// those opened without reading past the start. Files that are gone are
/// left out, so the check for each is made here, off the UI thread.
#[must_use]
pub fn visits(state_dir: &Path, n: usize) -> Vec<Visit> {
    let mut by_path: HashMap<PathBuf, Visit> = HashMap::new();
    for e in state::recent_in(state_dir) {
        by_path.entry(e.path.clone()).or_insert(Visit {
            path: e.path,
            at: e.saved_at,
            permille: e.permille.map(|p| p.min(1000)),
            words: e.words,
        });
    }
    for (path, at) in state::viewed_in(state_dir) {
        by_path
            .entry(path.clone())
            .and_modify(|v| v.at = v.at.max(at))
            .or_insert(Visit {
                path,
                at,
                permille: None,
                words: None,
            });
    }
    let mut all: Vec<Visit> = by_path.into_values().collect();
    all.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    all.into_iter()
        .filter(|v| v.path.is_file())
        .take(n)
        .collect()
}

/// What a card says about a document without opening it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glance {
    pub title: String,
    /// The opening words, after the title.
    pub excerpt: String,
}

/// Read the head of `path` for its title and first words.
#[must_use]
pub fn glance(path: &Path) -> Glance {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| clip::line(&n.to_string_lossy()));
    let title = scan::title_of(path)
        .map(|t| clip::line(&t))
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(name);
    let mut excerpt = String::new();
    if let Some(head) = scan::head_of(path) {
        let doc = carrel_core::Document::parse(&head);
        for b in 0..doc.block_count() {
            let b = carrel_core::BlockIdx(u32::try_from(b).unwrap_or(u32::MAX));
            // Prose only: a heading repeats the title, and code, tables and
            // front matter read as noise in three lines.
            if !matches!(
                doc.node_for_block(b).kind,
                carrel_core::NodeKind::Paragraph | carrel_core::NodeKind::Item
            ) {
                continue;
            }
            let text = clip::line(doc.block_text(b));
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            // A word or two on its own at the start is a logo's name or a
            // badge, not the first sentence.
            if text.is_empty()
                || text == title
                || (excerpt.is_empty() && text.split(' ').count() < 3)
            {
                continue;
            }
            if !excerpt.is_empty() {
                excerpt.push(' ');
            }
            excerpt.push_str(&text);
            if excerpt.chars().count() > 320 {
                break;
            }
        }
    }
    Glance {
        title,
        excerpt: excerpt.chars().take(320).collect(),
    }
}

/// How long ago `at` (seconds since the epoch) was, in words.
#[must_use]
pub fn ago(at: u64, now: u64) -> String {
    let s = now.saturating_sub(at);
    let say = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match s {
        0..60 => "just now".into(),
        60..3600 => say(s / 60, "minute"),
        3600..86_400 => say(s / 3600, "hour"),
        86_400..172_800 => "yesterday".into(),
        172_800..1_209_600 => say(s / 86_400, "day"),
        1_209_600..5_184_000 => say(s / 604_800, "week"),
        5_184_000..63_072_000 => say(s / 2_592_000, "month"),
        _ => say(s / 31_536_000, "year"),
    }
}

#[must_use]
pub fn epoch(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `n` of something, with its plural: `12,345 documents`.
#[must_use]
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", figure(n), if n == 1 { one } else { many })
}

/// A number with its thousands marked.
#[must_use]
pub fn figure(n: usize) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    grouped
}

/// A long stretch of reading, roundly: a figure and its unit.
#[must_use]
pub fn reading_time(minutes: u64) -> (String, &'static str) {
    match minutes {
        0 => ("<1".into(), "minute of reading"),
        1 => ("1".into(), "minute of reading"),
        2..=90 => (minutes.to_string(), "minutes of reading"),
        _ => (
            figure(usize::try_from(minutes.div_ceil(60)).unwrap_or(usize::MAX)),
            "hours of reading",
        ),
    }
}

/// What to replace to turn `old` into `new`: how many at the start stay, how
/// many after them go, and the stretch of `new` that takes their place.
#[must_use]
pub fn changed<'a, T: PartialEq>(old: &[T], new: &'a [T]) -> (usize, usize, &'a [T]) {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (head, old.len() - tail - head, &new[head..new.len() - tail])
}

/// A folder's own name; the home folder and `/` have theirs.
#[must_use]
pub fn place_name(path: &Path) -> String {
    if home().is_some_and(|h| h == path) {
        return "Home".into();
    }
    path.file_name().map_or_else(
        || clip::line(&path.to_string_lossy()),
        |n| clip::line(&n.to_string_lossy()),
    )
}

/// A path as people write it: `~` for the home folder.
#[must_use]
pub fn place_path(path: &Path) -> String {
    let shown = match home().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    };
    clip::line(&shown)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
}

#[must_use]
pub fn greeting(hour: i32) -> &'static str {
    match hour {
        5..12 => "Good morning.",
        12..17 => "Good afternoon.",
        17..23 => "Good evening.",
        _ => "Burning the late lamp.",
    }
}

/// Name order as people expect it: letter case aside, and `2` before `10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        if c != '0' || !s.is_empty() {
                            s.push(c);
                        }
                    }
                    s
                };
                let (m, n) = (run(&mut x), run(&mut y));
                let by = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if by != Ordering::Equal {
                    return by;
                }
            }
            (Some(p), Some(q)) => {
                let by = p.to_lowercase().cmp(q.to_lowercase());
                if by != Ordering::Equal {
                    return by;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(paths: &[&str]) -> Library {
        let found = paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64);
                (Path::new("/r").join(p), at, 1200)
            })
            .collect();
        Library::new(Path::new("/r"), found)
    }

    fn shown(l: &Library, rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match *r {
                Row::Folder { folder, depth } => {
                    format!("{}{}/", " ".repeat(depth), l.folders[folder].name)
                }
                Row::Doc { doc, depth } => format!("{}{}", " ".repeat(depth), l.docs[doc].name),
            })
            .collect()
    }

    #[test]
    fn folders_come_first_and_everything_below_is_indented() {
        let l = lib(&["b.md", "a.md", "docs/x.md", "docs/deep/y.md", "Ark/z.md"]);
        assert_eq!(
            shown(&l, &l.rows_under(0, &l.first_open())),
            [
                "Ark/", " z.md", "docs/", " deep/", "  y.md", " x.md", "a.md", "b.md"
            ]
        );
        assert_eq!(
            shown(&l, &l.rows_under(0, &HashSet::new())),
            ["Ark/", "docs/", "a.md", "b.md"]
        );
        let docs = l.folder_at(Path::new("/r/docs")).unwrap();
        assert_eq!(l.folders[docs].total, 2);
        assert_eq!(
            shown(&l, &l.rows_under(docs, &HashSet::new())),
            [" deep/", " x.md"],
            "one folder's own rows, at the depth they have in the whole tree"
        );
    }

    #[test]
    fn the_place_to_start_is_the_readme_else_the_newest() {
        let l = lib(&["a/README.md", "ReadMe.md", "z.md"]);
        assert_eq!(l.docs[l.start().unwrap()].rel, "ReadMe.md");
        let l = lib(&["a/README.md", "z.md"]);
        assert_eq!(l.docs[l.start().unwrap()].rel, "z.md");
        assert_eq!(lib(&[]).start(), None);
    }

    #[test]
    fn a_big_folder_starts_closed_and_a_small_one_open() {
        let many: Vec<String> = (0..200).map(|i| format!("d{}/n{i}.md", i % 9)).collect();
        let l = lib(&many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(l.rows_under(0, &l.first_open()).len(), 9);
        assert!(!lib(&["a/b.md"]).first_open().is_empty());
    }

    #[test]
    fn very_deep_folders_neither_recurse_nor_overflow() {
        let deep = format!("{}end.md", "d/".repeat(1500));
        let l = lib(&[&deep]);
        let all: HashSet<PathBuf> = l.folders.iter().map(|f| f.path.clone()).collect();
        assert_eq!(l.rows_under(0, &all).len(), 1501);
    }

    #[test]
    fn numbers_in_names_sort_as_numbers_and_case_does_not_matter() {
        let l = lib(&["10.md", "2.md", "Zed.md", "alpha.md", "02.md"]);
        assert_eq!(
            shown(&l, &l.rows_under(0, &HashSet::new())),
            ["02.md", "2.md", "10.md", "alpha.md", "Zed.md"]
        );
    }

    #[test]
    fn a_file_outside_the_folder_is_not_in_it() {
        let l = Library::new(
            Path::new("/r"),
            vec![("/elsewhere/a.md".into(), SystemTime::now(), 1)],
        );
        assert!(l.is_empty());
        assert!(l.rows_under(0, &HashSet::new()).is_empty());
        assert!(l.overview(SystemTime::now()).spines.is_empty());
    }

    #[test]
    fn the_filter_ranks_and_stops_at_its_cap() {
        let l = lib(&["docs/readme.md", "r/m/d/notes.md", "README.md", "other.md"]);
        let hits: Vec<_> = l
            .matching(" readme ", 9)
            .iter()
            .map(|&i| l.docs[i].rel.clone())
            .collect();
        assert_eq!(hits, ["README.md", "docs/readme.md"]);
        assert_eq!(l.matching("m", 2).len(), 2);
        assert!(l.matching("zzz", 9).is_empty());
        assert!(l.matching("readme zzz", 9).is_empty(), "every word counts");
        for q in ["docs readme", "readme docs"] {
            assert_eq!(l.matching(q, 9), l.matching("docs/readme", 9), "{q}");
        }
    }

    #[test]
    fn the_shelf_keeps_the_fullest_folders_in_name_order() {
        let mut paths = vec!["loose.md".to_string()];
        for f in 0..20 {
            for d in 0..=f {
                paths.push(format!("f{f}/{d}.md"));
            }
        }
        let l = lib(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        let o = l.overview(SystemTime::UNIX_EPOCH + Duration::from_secs(5000));
        assert_eq!(o.spines.len(), MAX_SPINES);
        assert_eq!(o.hidden, 5, "folders, and only folders");
        assert_eq!(o.spines[0].name, "f5");
        assert_eq!(o.spines[14].name, "f19");
        let last = o.spines.last().unwrap();
        assert_eq!(
            (last.folder, last.count),
            (0, 1),
            "one page keeps its place"
        );
        assert_eq!((o.docs, o.folders, o.changed), (211, 20, 211));
        assert_eq!(o.minutes, 211);
        let later = l.overview(SystemTime::UNIX_EPOCH + Duration::from_secs(9_000_000));
        assert_eq!(later.changed, 0);
        assert_eq!(l.docs[l.newest(1)[0]].name, "19.md");
    }

    #[test]
    fn visits_join_places_and_openings_and_drop_what_is_gone() {
        let d = tempfile::tempdir().unwrap();
        let state = d.path().join("state");
        let file = |n: &str| {
            let p = d.path().canonicalize().unwrap().join(n);
            std::fs::write(&p, "# T\n\ntext here").unwrap();
            p
        };
        let (a, b, c) = (file("a.md"), file("b.md"), file("c.md"));
        let doc = carrel_core::Document::parse("one\n\ntwo");
        let place = state::Place::kept(&doc, carrel_core::DocByte(5));
        state::save_position_in(&state, &a, Some(place), 400, 900).unwrap();
        state::note_viewed_in(&state, &a).unwrap();
        state::note_viewed_in(&state, &b).unwrap();
        state::note_viewed_in(&state, &c).unwrap();
        std::fs::remove_file(&c).unwrap();
        let v = visits(&state, 9);
        assert_eq!(v.len(), 2);
        let a = v.iter().find(|v| v.path == a).unwrap();
        assert_eq!((a.permille, a.words), (Some(400), Some(900)));
        assert_eq!(v.iter().find(|v| v.path == b).unwrap().permille, None);
        assert_eq!(visits(&state, 1).len(), 1);
    }

    #[test]
    fn a_glance_is_the_title_and_the_first_prose() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("n.md");
        std::fs::write(&p, "# The *Plan*\n\n![Logo](x.png)\n\n```\ncode\n```\n\nFirst **words** go\nhere.\n\n- item\n")
            .unwrap();
        let g = glance(&p);
        assert_eq!(g.title, "The Plan");
        assert_eq!(g.excerpt, "First words go here. item");
        std::fs::write(&p, "").unwrap();
        assert_eq!(glance(&p).title, "n.md");
        assert_eq!(glance(&d.path().join("gone.md")).title, "gone.md");
    }

    #[test]
    fn only_the_stretch_that_differs_is_replaced() {
        for (old, new) in [
            ("", ""),
            ("abc", "abc"),
            ("", "abc"),
            ("abc", ""),
            ("abc", "axxc"),
            ("aa", "aaa"),
            ("aaa", "aa"),
            ("abcabc", "abc"),
            ("xabc", "abcy"),
        ] {
            let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
            let (keep, gone, fresh) = changed(&o, &n);
            let mut got = o.clone();
            got.splice(keep..keep + gone, fresh.iter().copied());
            assert_eq!(got, n, "{old} to {new}");
        }
        assert_eq!(changed(&[1, 2, 3], &[1, 9, 3]), (1, 1, &[9][..]));
    }

    #[test]
    fn the_root_is_never_among_the_open_folders() {
        let l = lib(&["a/b/c/d.md", "e.md"]);
        assert_eq!(l.first_open().len(), 3);
        assert!(!l.first_open().contains(Path::new("/r")));
        let c = l.folder_at(Path::new("/r/a/b/c")).unwrap();
        assert_eq!(l.above(c), [Path::new("/r/a/b"), Path::new("/r/a")]);
        assert!(l.above(0).is_empty());
    }

    #[test]
    fn times_and_counts_read_as_words() {
        let day = 86_400;
        for (s, want) in [
            (0, "just now"),
            (60, "1 minute ago"),
            (7200, "2 hours ago"),
            (day, "yesterday"),
            (3 * day, "3 days ago"),
            (15 * day, "2 weeks ago"),
            (70 * day, "2 months ago"),
            (800 * day, "2 years ago"),
        ] {
            assert_eq!(ago(10_000_000_000 - s, 10_000_000_000), want);
        }
        assert_eq!(ago(50, 10), "just now", "a clock that ran ahead");
        assert_eq!(count(1, "document", "documents"), "1 document");
        assert_eq!(count(12_345, "document", "documents"), "12,345 documents");
        assert_eq!(reading_time(0), ("<1".into(), "minute of reading"));
        assert_eq!(reading_time(45), ("45".into(), "minutes of reading"));
        assert_eq!(reading_time(121), ("3".into(), "hours of reading"));
        assert_eq!(greeting(2), "Burning the late lamp.");
    }
}
