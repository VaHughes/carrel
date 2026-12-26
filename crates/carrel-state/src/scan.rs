//! Finding markdown files, without ever blocking a frame.
//!
//! NO RATATUI — `scripts/check-discipline.sh` rule 6.
//!
//! # Measured 2026-08-10
//!
//! `ignore::WalkBuilder` over `~/Documents` — 109,857 files, 6,352 directories,
//! warm page cache — found every `.md` in **6 ms** parallel with `.gitignore`
//! on, 10 ms single-threaded, 16 ms with `.gitignore` off. Honouring
//! `.gitignore` is not a cost: it prunes `.git`, `node_modules` and `target`
//! before descending, and is most of the speedup. `find` over the same tree
//! takes 63 ms, which is why that figure does not apply here.
//!
//! **Cold page cache, spinning disks and network mounts are not measured.**
//! That is what the cache is for; do not delete it on the strength of 6 ms.

use std::fmt::Write as _;

use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};
use std::time::{Duration, SystemTime};

/// One discovered markdown file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub mtime: SystemTime,
}

/// What a background walk reports.
#[derive(Debug)]
pub enum Msg {
    Found(Entry),
    /// Always sent when the walk ends, so the caller can drop the indicator.
    Done {
        unreadable: usize,
        /// How long the walk took, measured where it ran — a caller polling
        /// the channel only sees when it next looked. What a periodic
        /// rescan paces itself by.
        elapsed: std::time::Duration,
    },
}

fn builder(root: &Path) -> ignore::WalkBuilder {
    let mut b = ignore::WalkBuilder::new(root);
    b.git_ignore(true)
        .git_exclude(true)
        // Honour `.gitignore` even outside a git repository. `ignore` defaults
        // to requiring one, which means a plain directory with a `.gitignore`
        // gets walked in full — surprising, and it loses most of the pruning
        // that makes the walk fast. `fd` exposes the same switch as
        // `--no-require-git`.
        .require_git(false)
        // **`parents` defaults to TRUE**, and that default was doing real
        // damage. It reads `.gitignore` and `.ignore` in every ancestor of the
        // chosen root, so scanning `~/notes` also obeyed `~/.gitignore` — and
        // a `*.md` or `notes/` rule up there emptied the home screen with no
        // note and nothing to look at to find out why. `git_global` was worse
        // in kind: to resolve `core.excludesFile` it reads `~/.gitconfig`,
        // `$XDG_CONFIG_HOME/git/config` and `/etc/gitconfig`, none of which is
        // inside the directory the reader pointed at. README.md:34 and
        // carrel.1 both promise carrel "reads only the directory you point it
        // at"; these two lines are what makes that true rather than nearly
        // true. `git_global` is simply gone — a default of false is what we
        // want and stating it would only invite someone to flip it back.
        .parents(false)
        // Stated because the promise above rests on it and a default is not a
        // decision until someone writes it down: one `ln -s` inside a notes
        // directory would otherwise walk a whole home directory. Tested by
        // `a_symlink_out_of_the_root_is_never_followed`.
        .follow_links(false)
        .hidden(true);
    b
}

fn is_markdown(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "md" || x == "markdown")
}

fn entry_of(p: &Path) -> Entry {
    let mtime = std::fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    Entry {
        path: p.to_path_buf(),
        mtime,
    }
}

/// Walk synchronously, returning the entries and a count of unreadable paths.
///
/// For tests and the non-interactive path only — **never call this from the
/// paint path.**
#[must_use]
pub fn walk_blocking(root: &Path) -> (Vec<Entry>, usize) {
    let mut out = Vec::new();
    let mut unreadable = 0usize;
    for res in builder(root).build() {
        match res {
            Ok(e) if e.file_type().is_some_and(|t| t.is_file()) && is_markdown(e.path()) => {
                out.push(entry_of(e.path()));
            }
            Ok(_) => {}
            Err(_) => unreadable += 1,
        }
    }
    (out, unreadable)
}

/// Walk synchronously, handing each markdown file to `each` as it is
/// found, until `each` returns `false`. Returns whether the walk finished.
///
/// For a worker thread — **never call this from the paint path.**
pub fn walk_while(root: &Path, each: impl FnMut(Entry) -> bool) -> bool {
    walk_until(root, &AtomicBool::new(false), each)
}

/// [`walk_while`] that also ends, unfinished, once `stop` is set. It is
/// looked at for every entry, so a folder with no markdown in it can be
/// left too.
pub fn walk_until(root: &Path, stop: &AtomicBool, mut each: impl FnMut(Entry) -> bool) -> bool {
    for res in builder(root).build() {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        if let Ok(e) = res
            && e.file_type().is_some_and(|t| t.is_file())
            && is_markdown(e.path())
            && !each(entry_of(e.path()))
        {
            return false;
        }
    }
    true
}

/// Start a background walk. Returns immediately.
///
/// The receiver yields entries as they are found and always ends with
/// [`Msg::Done`], so the UI can drop its indicator on any outcome.
#[must_use]
pub fn spawn(root: &Path) -> Receiver<Msg> {
    let (tx, rx) = mpsc::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut unreadable = 0usize;
        for res in builder(&root).build() {
            match res {
                Ok(e) if e.file_type().is_some_and(|t| t.is_file()) && is_markdown(e.path()) => {
                    // A send error means the UI dropped the receiver — the user
                    // moved on. Stop walking rather than finish into the void.
                    if tx.send(Msg::Found(entry_of(e.path()))).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => unreadable += 1,
            }
        }
        let _ = tx.send(Msg::Done {
            unreadable,
            elapsed: started.elapsed(),
        });
    });
    rx
}

/// `$XDG_CACHE_HOME/carrel`, else `~/.cache/carrel`.
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    Some(crate::state::base_dir("XDG_CACHE_HOME", &[".cache"])?.join("carrel"))
}

/// The most `index-*` files kept. Same shape and the same reasoning as
/// [`crate::config::PLACE_CAP`]: one file per root ever opened, each up to
/// 110k lines, accumulating forever, is not state — it is a leak.
const CACHE_CAP: usize = 32;

/// The current cache format, in the file NAME.
///
/// Bumping it invalidates every cache deliberately and instantly: the new
/// build simply does not find the old files, and the eviction pass reclaims
/// them as it goes. A format change that reused the name would instead be
/// read as corruption, which is silent.
const CACHE_PREFIX: &str = "index-1-";

/// One cache file per root, named by a **stable** hash of the root path.
///
/// This was `DefaultHasher`, whose value std explicitly documents as
/// unspecified and free to change between releases. That is fine for a
/// `HashMap` and wrong for a filename that is written today and looked up by
/// a different build tomorrow: a toolchain upgrade silently orphaned every
/// cache on the machine and bought a full cold rescan with no way to
/// diagnose it. FNV-1a is written out here rather than pulled in, because
/// the whole point is that the algorithm cannot move under us, and because
/// this project counts its dependencies by kilobyte.
///
/// A 64-bit hash can collide; two roots sharing a name would show each other's
/// stale list for the fraction of a second before the live walk corrects it.
/// The cache is a hint, never truth — that is already the contract of
/// [`load_cache_in`].
fn cache_name(root: &Path) -> String {
    // FNV-1a, 64-bit: offset basis and prime as specified.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in root.as_os_str().as_encoded_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{CACHE_PREFIX}{h:016x}")
}

/// Delete all but the newest [`CACHE_CAP`] cache files, `keep` always among
/// them.
///
/// `keep` is passed explicitly rather than trusted to be newest: it was just
/// written, but several files written inside one mtime tick sort arbitrarily
/// against each other, and evicting the file the caller is about to read back
/// would be a fine way to make the cache useless on a coarse-grained
/// filesystem.
fn evict_caches(dir: &Path, keep: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut caches: Vec<(SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with(CACHE_PREFIX) && name != keep
        })
        .map(|e| {
            let mtime = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (mtime, e.path())
        })
        .collect();
    // Newest first, by name where the clock cannot tell them apart.
    caches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, p) in caches.into_iter().skip(CACHE_CAP - 1) {
        // A cache that will not delete is not worth a word to the reader; the
        // next save tries again.
        let _ = std::fs::remove_file(p);
    }
}

#[must_use]
pub fn load_cache(root: &Path) -> Vec<Entry> {
    cache_dir()
        .map(|d| load_cache_in(&d, root))
        .unwrap_or_default()
}

pub fn save_cache(root: &Path, entries: &[Entry]) {
    if let Some(d) = cache_dir() {
        save_cache_in(&d, root, entries);
    }
}

/// `<mtime seconds>\t<path>` per line, the path escaped by
/// `crate::state::escape_field` — same reason as the positions file, and
/// the same helper so there is only one answer to what an escaped path is.
///
/// A malformed line is skipped and a corrupt file is simply no cache. **The
/// cache is a hint, never truth** — the live walk is what decides what exists.
#[must_use]
pub fn load_cache_in(dir: &Path, root: &Path) -> Vec<Entry> {
    // Through `read_regular`: a FIFO where the cache should be must not
    // hold the first frame.
    let Some(text) = crate::state::read_regular(&dir.join(cache_name(root)))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
    else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| {
            let (secs, path) = l.split_once('\t')?;
            let secs: u64 = secs.parse().ok()?;
            Some(Entry {
                path: PathBuf::from(crate::state::unescape_field(path)),
                // Checked: `+` panics on a time the clock cannot hold, and
                // the number is whatever the file says.
                mtime: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs))?,
            })
        })
        .collect()
}

pub fn save_cache_in(dir: &Path, root: &Path, entries: &[Entry]) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let mut text = String::with_capacity(entries.len() * 64);
    for e in entries {
        let secs = e
            .mtime
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(
            text,
            "{secs}\t{}",
            crate::state::escape_field(&e.path.to_string_lossy())
        );
    }
    // A failed cache write is not worth surfacing: the next run just rescans.
    let name = cache_name(root);
    let _ = crate::state::write_atomic(&dir.join(&name), &text);
    evict_caches(dir, &name);
}

/// The document's own title: `title:` from frontmatter, else the first `#`
/// heading after it, else nothing.
///
/// **Reads only the head of the file.** A home screen paints fourteen rows;
/// reading 110k files to fill them is not affordable, so this takes the first
/// `TITLE_BYTES` and stops — unless a frontmatter block runs past them
/// (see `read_head`). Callers cache by `(path, mtime)`.
///
/// Frontmatter is found by the reader's own rule, and the title is read from
/// a line the reader's card shows as the `title` key — so a `---` rule
/// followed by `title:` prose, or a nested `title:`, is no title.
#[must_use]
pub fn title_of(path: &Path) -> Option<String> {
    let (head, fm, cut) = read_head(path, TITLE_BYTES, true)?;
    if let Some(t) = fm
        .as_ref()
        .and_then(|fm| frontmatter_title(&head[fm.body.clone()], fm.format))
    {
        return Some(t);
    }
    first_heading(&head, cut)
}

/// The first top-level `#` heading in `head`, found by parsing it the way
/// the reader does — so a `# x` inside a fenced or indented code block, or
/// inside a quote, is never a title, and a setext heading is one. `cut`
/// says the read stopped mid-file: the last, partial line is dropped
/// rather than read as half a heading.
fn first_heading(head: &str, cut: bool) -> Option<String> {
    use carrel_core::{BlockIdx, Document, NodeKind};
    let head = match head.rfind('\n') {
        Some(at) if cut => &head[..=at],
        _ => head,
    };
    let doc = Document::parse(head);
    (0..doc.block_count()).find_map(|b| {
        let b = BlockIdx(b as u32);
        let node = doc.node_for_block(b);
        if !matches!(node.kind, NodeKind::Heading { level: 1 })
            || node.quote_depth > 0
            || node.indent > 0
        {
            return None;
        }
        let h = doc.block_text(b).trim();
        (!h.is_empty()).then(|| h.chars().take(120).collect())
    })
}

/// The `title` a frontmatter body declares, quotes trimmed and capped at
/// 120 characters — `None` when it declares none, or an empty one. Key
/// lines are [`carrel_core::meta_split`]'s, at the block's own separator.
#[must_use]
pub fn frontmatter_title(body: &str, format: carrel_core::MetaFormat) -> Option<String> {
    body.lines().find_map(|line| {
        let m = carrel_core::meta_split(line, format)?;
        if crate::tags::unquote_key(&line[..m.key_end]) != "title" {
            return None;
        }
        let v = line[m.value..].trim().trim_matches(['"', '\'']).trim();
        (!v.is_empty()).then(|| v.chars().take(120).collect())
    })
}

/// The frontmatter block that opens a regular file, and the text it was
/// found in (`body` and `end` index that text) — `None` when the file has
/// none, is not a regular file, or cannot be read. See `read_head`.
#[must_use]
pub fn read_front(path: &Path, first: usize) -> Option<(String, carrel_core::Frontmatter)> {
    let (text, fm, _) = read_head(path, first, false)?;
    Some((text, fm?))
}

/// The first `first` bytes of a regular file as text, and the frontmatter
/// block that opens it — found by [`carrel_core::frontmatter`], the rule the
/// reader itself parses with, so a scan cannot disagree with the card.
///
/// When the head opens with a fence but holds no closing one and the read
/// was cut short, the read continues to [`FRONTMATTER_MAX`] rather than give
/// up on a long block — and a block still unclosed there is no frontmatter:
/// half a tag list is a wrong answer that looks like a right one.
///
/// A file that does not open with a fence is dismissed from its first bytes;
/// its text is decoded only when `unfenced` asks for it, since the tag scan
/// reads thousands of such files and wants nothing from them.
///
/// `None` for anything that is not a regular file — a FIFO named `notes.md`
/// blocks whoever opens it until someone writes — or cannot be read.
///
/// The third value says the file goes on past the text returned, so its
/// last line may be cut in half. It is learned by asking for one byte more
/// than is kept, never guessed from the text: the lossy decode changes the
/// length, and whether frontmatter was found says nothing about where the
/// file ends.
fn read_head(
    path: &Path,
    first: usize,
    unfenced: bool,
) -> Option<(String, Option<carrel_core::Frontmatter>, bool)> {
    use std::io::Read as _;
    let (mut f, _) = crate::state::open_regular(path).ok()?;
    // One read: a short file costs one syscall, where `read_to_end` would
    // spend a second finding its end. The extra byte is how a file that
    // ends exactly at `first` is told from one that goes on.
    let mut buf = vec![0u8; first + 1];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    let mut cut = n > first;
    let head = &buf[..n.min(first)];
    let start = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    if !(start.starts_with(b"---") || start.starts_with(b"+++")) {
        let text = if unfenced {
            String::from_utf8_lossy(head).into_owned()
        } else {
            String::new()
        };
        return Some((text, None, cut));
    }
    let mut text = String::from_utf8_lossy(head).into_owned();
    let mut fm = carrel_core::frontmatter(&text);
    if fm.is_none() && cut {
        // `buf` already holds the byte past `first`; read on to one past
        // the limit, for the same reason.
        let max = usize::try_from(FRONTMATTER_MAX).unwrap_or(usize::MAX);
        let _ = f
            .take(FRONTMATTER_MAX.saturating_sub(buf.len() as u64) + 1)
            .read_to_end(&mut buf);
        cut = buf.len() > max;
        buf.truncate(max);
        text = String::from_utf8_lossy(&buf).into_owned();
        fm = carrel_core::frontmatter(&text);
    }
    Some((text, fm, cut))
}

/// How far `read_head` keeps reading for a closing fence before deciding
/// the opening `---` was a rule, not frontmatter.
pub const FRONTMATTER_MAX: u64 = 64 * 1024;

/// The first [`HEAD_BYTES`] of a file as text, for the home screen's preview.
///
/// A whole number of lines: when the file is longer than the read, the last,
/// partial line is dropped rather than shown cut in half. `None` for anything
/// that is not a regular file — a FIFO named `notes.md` would block whoever
/// opened it — or cannot be read.
#[must_use]
pub fn head_of(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let (file, _) = crate::state::open_regular(path).ok()?;
    let mut buf = Vec::with_capacity(HEAD_BYTES);
    file.take(HEAD_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .ok()?;
    let truncated = buf.len() > HEAD_BYTES;
    buf.truncate(HEAD_BYTES);
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if truncated && let Some(cut) = text.rfind('\n') {
        text.truncate(cut + 1);
    }
    Some(text)
}

/// How much of a file the preview reads. A screenful, several times over.
pub const HEAD_BYTES: usize = 8 * 1024;

/// How much of a file to read looking for its title. A frontmatter block and
/// a first heading live well inside this.
const TITLE_BYTES: usize = 2048;

#[cfg(test)]
mod title_tests {
    use super::*;

    fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn frontmatter_title_wins_then_the_first_heading() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            title_of(&write(
                d.path(),
                "a.md",
                "---\ntitle: The Real Name\ntags: [x]\n---\n\n# Something Else\n"
            )),
            Some("The Real Name".into())
        );
        assert_eq!(
            title_of(&write(d.path(), "b.md", "# Just A Heading\n\nbody\n")),
            Some("Just A Heading".into())
        );
        assert_eq!(
            title_of(&write(d.path(), "c.md", "no title at all\n")),
            None
        );
        // Quoted and TOML forms.
        assert_eq!(
            title_of(&write(d.path(), "d.md", "---\ntitle: \"Quoted\"\n---\n")),
            Some("Quoted".into())
        );
        assert_eq!(
            title_of(&write(d.path(), "e.md", "+++\ntitle = \"Toml\"\n+++\n")),
            Some("Toml".into())
        );
    }

    /// The title is a heading the reader shows, so nothing inside code is
    /// one: not a fenced block of either kind or any fence length, not an
    /// indented block, not a fence left open to the end of the head — and
    /// not a heading cut in half where the read stopped.
    #[test]
    fn a_hash_line_inside_code_is_not_a_title() {
        let d = tempfile::tempdir().unwrap();
        for (i, src) in [
            "```sh\n    # not this\n# nor this\n```\n\n# Real\n",
            "~~~\n# tilde fenced\n~~~\n# Real\n",
            "````\n```\n# inner\n```\n# still code\n````\n\n# Real\n",
            "para\n\n    # indented code\n\n# Real\n",
            "---\ntags: [x]\n---\n```\n# fenced after frontmatter\n```\n# Real\n",
            "> # a quote's heading\n\n# Real\n",
        ]
        .iter()
        .enumerate()
        {
            let p = write(d.path(), &format!("{i}.md"), src);
            assert_eq!(title_of(&p), Some("Real".into()), "{src:?}");
        }
        let open = write(d.path(), "open.md", "```\n# never closed\n");
        assert_eq!(title_of(&open), None);
        // A setext heading is a level-one heading too.
        let setext = write(d.path(), "setext.md", "Underlined\n==========\n");
        assert_eq!(title_of(&setext), Some("Underlined".into()));
        // A heading straddling the end of the read is not half a title.
        let cut = format!("{}\n# Straddling the cut\n", "x".repeat(TITLE_BYTES - 10));
        assert_eq!(title_of(&write(d.path(), "cut.md", &cut)), None);
    }

    /// Whether the read was cut is a fact about the FILE — did it go on past
    /// what was read — not about frontmatter or the decoded length. The rule
    /// this replaces asked `fm.is_none()`, so after any frontmatter a
    /// heading straddling the end of the read came back as "Straddl"; and it
    /// measured the lossy-decoded text, so a file that ended exactly at the
    /// read lost a complete last-line heading.
    #[test]
    fn a_heading_cut_by_the_read_is_no_title_and_one_that_ends_the_file_is() {
        let d = tempfile::tempdir().unwrap();
        let fm = "---\nauthor: x\n---\n";
        let straddle = format!(
            "{fm}{}\n# Straddling the cut\n",
            "x".repeat(TITLE_BYTES - fm.len() - 10)
        );
        assert_eq!(title_of(&write(d.path(), "fm-cut.md", &straddle)), None);

        // The file ends exactly where the read does, on a heading with no
        // newline after it: nothing was cut, and the heading is whole.
        let tail = "\n# Ends the file";
        let whole = format!("{}{tail}", "x".repeat(TITLE_BYTES - tail.len()));
        assert_eq!(whole.len(), TITLE_BYTES);
        assert_eq!(
            title_of(&write(d.path(), "whole.md", &whole)),
            Some("Ends the file".into())
        );
        let with_fm = format!(
            "{fm}{}{tail}",
            "x".repeat(TITLE_BYTES - fm.len() - tail.len())
        );
        assert_eq!(
            title_of(&write(d.path(), "whole-fm.md", &with_fm)),
            Some("Ends the file".into())
        );
        // Frontmatter longer than the first read is read on to its fence;
        // the file ends inside that longer read, so it is not cut either.
        let long = format!("---\nnotes: {}\n---\n{tail}", "y".repeat(TITLE_BYTES * 2));
        assert_eq!(
            title_of(&write(d.path(), "long-fm.md", &long)),
            Some("Ends the file".into())
        );
    }

    #[test]
    fn a_heading_far_past_the_head_is_not_read() {
        let d = tempfile::tempdir().unwrap();
        let body = format!("{}\n# Too Late\n", "x".repeat(TITLE_BYTES * 2));
        assert_eq!(title_of(&write(d.path(), "big.md", &body)), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_walk_can_be_stopped_where_there_is_no_markdown() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a.txt"), "x").unwrap();
        assert!(walk_until(d.path(), &AtomicBool::new(false), |_| true));
        assert!(!walk_until(d.path(), &AtomicBool::new(true), |_| true));
    }

    /// Two `.md` files, one `.txt`, one inside a gitignored directory, one nested.
    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a.md"), "# a").unwrap();
        fs::write(d.path().join("b.md"), "# b").unwrap();
        fs::write(d.path().join("c.txt"), "not markdown").unwrap();
        fs::write(d.path().join(".gitignore"), "skipped/\n").unwrap();
        fs::create_dir(d.path().join("skipped")).unwrap();
        fs::write(d.path().join("skipped").join("d.md"), "# d").unwrap();
        fs::create_dir(d.path().join("sub")).unwrap();
        fs::write(d.path().join("sub").join("e.md"), "# e").unwrap();
        d
    }

    fn names(entries: &[Entry]) -> Vec<String> {
        let mut v: Vec<String> = entries
            .iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn finds_markdown_and_nothing_else() {
        let d = fixture();
        let (entries, _) = walk_blocking(d.path());
        assert_eq!(names(&entries), vec!["a.md", "b.md", "e.md"]);
    }

    #[test]
    fn honours_gitignore() {
        let d = fixture();
        let (entries, _) = walk_blocking(d.path());
        assert!(
            !names(&entries).contains(&"d.md".to_string()),
            "an ignored directory must not be walked",
        );
    }

    #[test]
    fn a_missing_root_yields_nothing_rather_than_panicking() {
        let (entries, _) = walk_blocking(Path::new("/nonexistent/xyzzy"));
        assert_eq!(entries, [] as [crate::scan::Entry; 0]);
    }

    #[test]
    fn the_background_walk_finds_the_same_files() {
        let d = fixture();
        let rx = spawn(d.path());
        let mut found = Vec::new();
        let mut done = false;
        for msg in rx {
            match msg {
                Msg::Found(e) => found.push(e),
                Msg::Done { .. } => done = true,
            }
        }
        assert!(done, "the walk must always report completion");
        assert_eq!(names(&found), vec!["a.md", "b.md", "e.md"]);
    }

    #[test]
    fn the_cache_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let root = Path::new("/some/root");
        assert_eq!(load_cache_in(d.path(), root), [] as [crate::scan::Entry; 0]);

        let entries = vec![Entry {
            path: PathBuf::from("/some/root/a.md"),
            mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        }];
        save_cache_in(d.path(), root, &entries);
        assert_eq!(load_cache_in(d.path(), root), entries);
    }

    #[test]
    fn different_roots_do_not_share_a_cache() {
        let d = tempfile::tempdir().unwrap();
        let e = vec![Entry {
            path: PathBuf::from("/a/x.md"),
            mtime: SystemTime::UNIX_EPOCH,
        }];
        save_cache_in(d.path(), Path::new("/a"), &e);
        assert_eq!(
            load_cache_in(d.path(), Path::new("/b")),
            [] as [crate::scan::Entry; 0]
        );
    }

    /// The name is written to disk and read back by a *later build*, so it has
    /// to be a fixed function of the path and nothing else. `DefaultHasher` is
    /// documented by std as unspecified and free to change between releases:
    /// under it, a toolchain upgrade orphans every cache on the machine and
    /// costs a silent cold rescan. This literal is the guard — if it has to be
    /// edited, every existing cache has just been abandoned, and the format
    /// version in the prefix is what should have been bumped instead.
    #[test]
    fn the_cache_name_is_stable_across_builds() {
        assert_eq!(
            cache_name(Path::new("/some/root")),
            "index-1-ba0024f154c745cf"
        );
        assert_eq!(cache_name(Path::new("/a")), "index-1-07d66707b49cd92d");
        assert_eq!(cache_name(Path::new("/b")), "index-1-07d66407b49cd414");
    }

    /// One `index-*` file per root ever opened, each up to 110k lines, and
    /// nothing ever deleted them — the one piece of carrel's state with no
    /// cap, in a project where `PLACE_CAP` and the positions `CAP` are the
    /// house rule.
    #[test]
    fn the_cache_directory_is_capped_and_evicts_the_oldest() {
        let d = tempfile::tempdir().unwrap();
        let e = |n: &str| {
            vec![Entry {
                path: PathBuf::from(n),
                mtime: SystemTime::UNIX_EPOCH,
            }]
        };
        for i in 0..(CACHE_CAP + 12) {
            save_cache_in(d.path(), Path::new(&format!("/root{i}")), &e("/x.md"));
        }
        let files = fs::read_dir(d.path()).unwrap().count();
        assert_eq!(files, CACHE_CAP, "one file per root ever opened, forever");
        // The one just written is certainly not the one evicted.
        let newest = format!("/root{}", CACHE_CAP + 11);
        assert_eq!(load_cache_in(d.path(), Path::new(&newest)), e("/x.md"));
    }

    /// A path may contain a TAB or a NEWLINE; the cache is TAB-separated with
    /// the path last and one entry per line. See `state::escape_field`.
    #[test]
    fn a_cached_path_with_a_tab_or_a_newline_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let root = Path::new("/some/root");
        let entries: Vec<Entry> = ["/r/with\ttab.md", "/r/with\nnewline.md", "/r/with\\a.md"]
            .iter()
            .map(|p| Entry {
                path: PathBuf::from(p),
                mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(9),
            })
            .collect();
        save_cache_in(d.path(), root, &entries);
        assert_eq!(load_cache_in(d.path(), root), entries);
    }

    /// `ignore` defaults `parents` to TRUE, so a scan of `~/notes` also reads
    /// `~/.gitignore` and every `.gitignore` above it. A `*.md` rule up there
    /// empties the home screen with no note and no way to find out why — and
    /// README.md:34 claims carrel "reads only the directory you point it at".
    #[test]
    fn an_ignore_file_above_the_root_is_not_read() {
        let outer = tempfile::tempdir().unwrap();
        fs::write(outer.path().join(".gitignore"), "*.md\nnotes/\n").unwrap();
        let root = outer.path().join("vault");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("kept.md"), "# kept").unwrap();
        fs::create_dir(root.join("notes")).unwrap();
        fs::write(root.join("notes").join("also.md"), "# also").unwrap();

        let (entries, _) = walk_blocking(&root);
        assert_eq!(
            names(&entries),
            vec!["also.md", "kept.md"],
            "a rule outside the chosen root must not reach inside it",
        );
    }

    /// `follow_links` defaults to false, and the privacy claim in README.md:34
    /// and carrel.1 depends on that default rather than on anything either
    /// document says. A symlink is one `ln -s` away from making a scan of a
    /// notes directory read someone's whole home.
    #[test]
    fn a_symlink_out_of_the_root_is_never_followed() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("escaped.md"), "# secret").unwrap();
        let d = fixture();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), d.path().join("away")).unwrap();

        let (entries, _) = walk_blocking(d.path());
        assert!(
            !names(&entries).contains(&"escaped.md".to_string()),
            "the walk left the root through a symlink: {:?}",
            names(&entries),
        );
    }

    #[test]
    fn a_corrupt_cache_is_no_cache_rather_than_an_error() {
        let d = tempfile::tempdir().unwrap();
        let root = Path::new("/some/root");
        save_cache_in(d.path(), root, &[]);
        fs::write(d.path().join(cache_name(root)), "\u{0}not a cache\nnope").unwrap();
        assert_eq!(load_cache_in(d.path(), root), [] as [crate::scan::Entry; 0]);
    }

    /// A number in a cache file is whatever someone wrote there. A time no
    /// clock can hold panicked the addition, and with it every start in
    /// that folder until the file was deleted; the line is skipped instead,
    /// and the lines around it still read.
    #[test]
    fn a_cached_time_no_clock_can_hold_costs_only_its_line() {
        let d = tempfile::tempdir().unwrap();
        let root = Path::new("/some/root");
        fs::write(
            d.path().join(cache_name(root)),
            "1700000000\t/a.md\n18446744073709551615\t/b.md\n\
             9223372036854775808\t/c.md\n-1\t/d.md\n7\t/e.md\n",
        )
        .unwrap();
        let got: Vec<PathBuf> = load_cache_in(d.path(), root)
            .into_iter()
            .map(|e| e.path)
            .collect();
        assert_eq!(got.first(), Some(&PathBuf::from("/a.md")));
        assert_eq!(got.last(), Some(&PathBuf::from("/e.md")));
        assert!(!got.contains(&PathBuf::from("/b.md")), "{got:?}");
        // Whatever was kept goes back out without a panic either.
        let kept = load_cache_in(d.path(), root);
        save_cache_in(d.path(), root, &kept);
        assert_eq!(load_cache_in(d.path(), root), kept);
    }
}
