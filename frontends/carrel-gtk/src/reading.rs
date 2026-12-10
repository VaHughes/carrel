//! Everything the desktop reader decides that needs no display: reading a
//! file, building its page, mapping doc bytes to the page's text nodes and
//! back, what a link click does, and the outline. The window in `main.rs`
//! only wires these to widgets, so all of this is tested without a screen.

use std::{
    io::{self, Read},
    ops::Range,
    path::{Path, PathBuf},
};

use carrel_core::{Document, LinkId, NodeKind, html};
use carrel_state::links;

/// The largest document the desktop reader opens.
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;

const STYLE: &str = include_str!("reader.css");

/// One opened document: its model, its page and the page's text-node map.
pub struct Opened {
    pub path: PathBuf,
    pub doc: std::sync::Arc<Document>,
    // UTF-16 offsets at character boundaries around each 256-byte interval.
    offsets: Vec<(usize, usize)>,
    pub page: html::Page,
    /// Each segment's length in UTF-16 units — what the page's text nodes
    /// report, so the controller can check the map before trusting it.
    pub utf16: Vec<u32>,
    pub words: u32,
}

/// Read `path` as a document: a regular file, at most [`MAX_BYTES`], text.
pub fn read(path: &Path) -> io::Result<String> {
    let (file, size) = carrel_state::state::open_regular(path)?;
    let too_large = || {
        io::Error::other(format!(
            "the desktop reader opens documents up to {} MiB",
            MAX_BYTES >> 20
        ))
    };
    if size > MAX_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(too_large());
    }
    let (src, _) =
        carrel_state::text::decode_document_bounded(bytes, MAX_BYTES as usize).map_err(|e| {
            if e.kind() == io::ErrorKind::FileTooLarge {
                too_large()
            } else {
                e
            }
        })?;
    Ok(src)
}

/// Parse `src` (read from `path`) and build its page. Images load only from
/// inside `root`, exactly as in the terminal reader: a document is
/// untrusted, and where it points is not its to choose.
pub fn open(path: &Path, src: &str, root: &Path) -> Opened {
    let doc = if carrel_core::looks_like_diff(src) && is_patch(path) {
        Document::parse(&carrel_core::to_markdown(src))
    } else {
        Document::parse(src)
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let image = |url: &str| image_source(dir, root, url);
    let page = html::page_with(&doc, &image);
    let utf16 = page
        .segments
        .iter()
        .map(|r| {
            let n = doc.text[r.start as usize..r.end as usize]
                .encode_utf16()
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        })
        .collect();
    let words = u32::try_from(doc.text.split_whitespace().count()).unwrap_or(u32::MAX);
    let mut offsets = vec![(0, 0)];
    let mut units = 0;
    for (byte, ch) in doc.text.char_indices() {
        if byte - offsets.last().unwrap().0 >= 256 {
            offsets.push((byte, units));
        }
        units += ch.len_utf16();
    }
    Opened {
        offsets,
        path: path.to_path_buf(),
        doc: std::sync::Arc::new(doc),
        page,
        utf16,
        words,
    }
}

/// A `.diff` or `.patch` file reads as a diff; a `.md` never does.
fn is_patch(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("diff") || e.eq_ignore_ascii_case("patch"))
}

/// The whole HTML document: a policy that allows nothing to run or load but
/// local images and this stylesheet, then the emitted page.
#[must_use]
pub fn document_html(opened: &Opened, dark: bool) -> String {
    let body = if opened.page.html.is_empty() {
        // Said in a pseudo-element, so it is no text node: the page still
        // matches its (empty) segment table, and nothing warns.
        "<p class=\"empty\" data-empty=\"This document is empty.\"></p>"
    } else {
        &opened.page.html
    };
    shell(body, dark)
}

/// The page shown before any document is open.
#[must_use]
pub fn welcome_html(dark: bool) -> String {
    shell(
        "<div class=\"welcome\"><p class=\"title\">Carrel</p>\
         <p>Choose <b>Open…</b> or drop a Markdown file on this window to start reading.</p></div>",
        dark,
    )
}

fn shell(body: &str, dark: bool) -> String {
    let class = if dark { " class=\"dark\"" } else { "" };
    format!(
        "<!doctype html><html{class}><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         img-src file:; style-src 'unsafe-inline'\">\
         <style>{STYLE}</style></head><body>{body}</body></html>"
    )
}

/// The `src` an image may load from, or `None`: the terminal reader's rule
/// ([`links::local_image`], [`links::escapes_root`]), and a path must name
/// a regular file. A root that no longer exists (renamed while open) lets
/// nothing in, where `escapes_root` alone would let everything.
fn image_source(dir: &Path, root: &Path, url: &str) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let path = links::local_image(Some(dir), url)?.canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then(|| file_uri(&path))
}

/// A `file://` URI for an absolute path, every byte outside the unreserved
/// set and `/` percent-encoded.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A page position: text node `seg`, `off` UTF-16 units into it.
pub type Point = (u32, u32);

/// Doc byte `at` as a page position, snapping forward to the next text the
/// page shows (a byte in a gap — a separator, a rule — has no node).
#[must_use]
pub fn point_of(opened: &Opened, at: u32) -> Option<Point> {
    let segs = &opened.page.segments;
    let i = segs.partition_point(|r| r.end <= at);
    let seg = segs.get(i)?;
    let at = at.max(seg.start);
    Some((u32::try_from(i).ok()?, utf16_between(opened, seg.start, at)))
}

/// A page position back to its doc byte. A position past a node's end, or
/// inside a surrogate pair, lands at the nearest boundary before it.
#[must_use]
pub fn byte_of(opened: &Opened, (seg, off): Point) -> Option<u32> {
    let r = opened.page.segments.get(seg as usize)?;
    let target =
        absolute_utf16(opened, r.start) + off.min(*opened.utf16.get(seg as usize)?) as usize;
    let i = opened
        .offsets
        .partition_point(|&(_, units)| units <= target)
        - 1;
    let (start, mut units) = opened.offsets[i];
    let text = &opened.doc.text[start..r.end as usize];
    for (at, ch) in text.char_indices() {
        let next = units + ch.len_utf16();
        if next > target {
            return u32::try_from(start + at).ok();
        }
        units = next;
    }
    Some(r.end)
}

/// A search hit as a page range `[start seg, start off, end seg, end off]`.
/// The start snaps forward and the end backward to text the page shows —
/// the wrap-affinity pair once more — and a hit wholly in a gap is `None`.
#[must_use]
pub fn range_of(opened: &Opened, hit: &Range<u32>) -> Option<[u32; 4]> {
    let segs = &opened.page.segments;
    let first = segs.partition_point(|r| r.end <= hit.start);
    let last = segs.partition_point(|r| r.start < hit.end).checked_sub(1)?;
    if first > last {
        return None;
    }
    let (a, z) = (&segs[first], &segs[last]);
    let start = hit.start.max(a.start);
    let end = hit.end.min(z.end);
    Some([
        u32::try_from(first).ok()?,
        utf16_between(opened, a.start, start),
        u32::try_from(last).ok()?,
        utf16_between(opened, z.start, end),
    ])
}

fn utf16_between(opened: &Opened, from: u32, to: u32) -> u32 {
    (absolute_utf16(opened, to) - absolute_utf16(opened, from)) as u32
}

fn absolute_utf16(opened: &Opened, at: u32) -> usize {
    let text = &opened.doc.text;
    let byte = text.floor_char_boundary((at as usize).min(text.len()));
    let i = opened.offsets.partition_point(|&(b, _)| b <= byte) - 1;
    let (start, units) = opened.offsets[i];
    units + text[start..byte].encode_utf16().count()
}

/// What a click on a link does. A reader does not spawn programs: a web
/// address is copied, never opened (settled 2026-08-22).
#[derive(Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Put this on the clipboard.
    Copy(String),
    /// Scroll to this doc byte in the document being read.
    Jump(u32),
    /// Open this file, then go to `fragment` in it. `outside` says it lies
    /// outside the folder being read, which asks first.
    Open {
        path: PathBuf,
        fragment: Option<String>,
        outside: bool,
    },
    /// Nothing to go to; the reason, for the status line.
    Nowhere(String),
}

/// What the link `id` of `opened` does, reading inside `root`.
#[must_use]
pub fn link_action(opened: &Opened, root: &Path, id: u32) -> LinkAction {
    let Some(dest) = opened.doc.links.get(id as usize) else {
        return LinkAction::Nowhere("That link is no longer in the document.".into());
    };
    let dest: &str = dest;
    if links::has_scheme(dest) {
        return match links::copyable_url(dest) {
            Some(url) => LinkAction::Copy(url),
            None => LinkAction::Nowhere("That link is too long to copy.".into()),
        };
    }
    let dir = opened.path.parent().unwrap_or(Path::new("."));
    let (bare, fragment) = match dest.split_once('#') {
        Some((bare, frag)) => (bare, Some(frag.to_string()).filter(|f| !f.is_empty())),
        None => (dest, None),
    };
    if bare.is_empty() {
        let Some(frag) = fragment else {
            return LinkAction::Nowhere("That link points nowhere.".into());
        };
        return match links::fragment_target(&opened.doc, &frag) {
            Some(at) => LinkAction::Jump(at),
            None => LinkAction::Nowhere(format!(
                "No heading #{} in this document.",
                carrel_state::clip::line(&frag)
            )),
        };
    }
    let path = if opened.doc.is_wikilink(LinkId(id)) {
        // The terminal reader's rule: a note is looked for beside this
        // document, or at the path its name spells when that stays inside
        // the folder being read; a name that leads out of it is asked about
        // before anything there is looked at.
        let found = carrel_state::wiki::Resolver::new(dir, &[])
            .within(Some(root))
            .resolve(bare);
        match found {
            Some(path) => path,
            None => {
                return match carrel_state::wiki::outside_target(dir, Some(root), bare) {
                    Some(path) => LinkAction::Open {
                        path,
                        fragment,
                        outside: true,
                    },
                    None => LinkAction::Nowhere(format!(
                        "No note named {} beside this document.",
                        carrel_state::clip::line(bare)
                    )),
                };
            }
        }
    } else {
        links::resolve_local(dir, bare)
    };
    if path.is_dir() {
        return LinkAction::Nowhere(format!("{} is a folder; Carrel opens files.", shown(&path)));
    }
    if !path.is_file() {
        return LinkAction::Nowhere(format!("{} does not exist.", shown(&path)));
    }
    // Resolved, so the question asked about an outside file names where it
    // really is — not `repo/../notes.md`, and not a link's name for a
    // file a symlink sends elsewhere.
    let path = path.canonicalize().unwrap_or(path);
    // A link back to this very page is a jump, not a reload onto Back.
    if opened.path.canonicalize().is_ok_and(|me| me == path) {
        return match fragment
            .as_deref()
            .map(|f| (f, links::fragment_target(&opened.doc, f)))
        {
            None => LinkAction::Jump(0),
            Some((_, Some(at))) => LinkAction::Jump(at),
            Some((f, None)) => LinkAction::Nowhere(format!(
                "No heading #{} in this document.",
                carrel_state::clip::line(f)
            )),
        };
    }
    let inside = root.canonicalize().is_ok_and(|root| path.starts_with(root));
    LinkAction::Open {
        path,
        fragment,
        outside: !inside,
    }
}

/// The status line after a link's address was copied. Only a web address
/// is worth a browser: anything else (`javascript:` above all) is copied
/// as it is, and the reader is not told to go and run it.
#[must_use]
pub fn copied_note(url: &str) -> String {
    let shown = carrel_state::clip::line(url);
    let lower = url.trim_start().to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        format!("Copied {shown} — paste it into your browser to open it.")
    } else {
        format!("Copied {shown}.")
    }
}

/// Where link `id` goes, as the status line says it on hover.
#[must_use]
pub fn link_destination(opened: &Opened, id: u32) -> Option<String> {
    let dest: &str = opened.doc.links.get(id as usize)?;
    let shown = carrel_state::clip::line(dest);
    Some(if links::has_scheme(dest) {
        format!("{shown} — click to copy")
    } else {
        shown
    })
}

/// The status line for a document that would not open: its name, which is
/// what the reader chose, and the reason in plain words. A full path pushes
/// the reason off the end of the line, and `(os error 2)` says nothing a
/// reader can act on.
#[must_use]
pub fn cannot_open(path: &Path, e: &io::Error) -> String {
    let name = path.file_name().map_or_else(|| path.as_os_str(), |n| n);
    format!(
        "Could not open {}: {}.",
        carrel_state::clip::line(&name.to_string_lossy()),
        // The shared wording names the program in lower case, as the
        // terminal does; in a window titled "Carrel" it is a name.
        carrel_state::text::open_failure_reason(e).replace("carrel reads", "Carrel reads")
    )
}

/// A path for a message: one line, no control characters.
#[must_use]
pub fn shown(path: &Path) -> String {
    carrel_state::clip::line(&path.display().to_string())
}

/// One outline row: heading level, its text, and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub title: String,
    pub at: u32,
}

/// The document's headings, in order.
#[must_use]
pub fn outline(doc: &Document) -> Vec<Heading> {
    doc.nodes
        .iter()
        .filter_map(|node| match node.kind {
            NodeKind::Heading { level } => Some(Heading {
                level,
                title: carrel_state::clip::line(
                    &doc.text[node.doc.start as usize..node.doc.end as usize],
                ),
                at: node.doc.start,
            }),
            _ => None,
        })
        .collect()
}

/// The outline row of the section that `at` is in: the last heading that
/// starts at or before it.
#[must_use]
pub fn section_row(headings: &[Heading], at: u32) -> Option<usize> {
    headings.partition_point(|h| h.at <= at).checked_sub(1)
}

/// The idle status line: how far, and how long is left, by the terminal
/// reader's estimate ([`carrel_state::text::minutes_left`]). Under half a
/// minute it says nothing more, as the terminal does, until the bottom.
#[must_use]
pub fn progress(words: u32, permille: u16) -> String {
    let words = usize::try_from(words).unwrap_or(usize::MAX);
    let left = match carrel_state::text::minutes_left(words, f64::from(permille) / 1000.0) {
        Some(1) => " · 1 min left".to_string(),
        Some(n) => format!(" · {n} min left"),
        None if permille >= 1000 => " · the end".to_string(),
        None => String::new(),
    };
    format!("{}%{left}", permille / 10)
}

/// The reading position after the page reports where its top is. A report
/// with no text position (nothing but an image or a gap under the probe)
/// keeps the position it had: only a page scrolled to the very top means the
/// start, and falling back to byte 0 anywhere else would save the start as
/// the place to resume and lose the outline's current section.
#[must_use]
pub fn top_after(previous: u32, reported: Option<u32>, permille: u16) -> u32 {
    match reported {
        Some(at) => at,
        None if permille == 0 => 0,
        None => previous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_dark_exactly_when_the_window_says_so() {
        let o = opened("# Title");
        assert!(document_html(&o, true).starts_with("<!doctype html><html class=\"dark\">"));
        assert!(document_html(&o, false).starts_with("<!doctype html><html><head>"));
        assert!(welcome_html(true).contains("<html class=\"dark\">"));
        assert!(
            !STYLE.contains("prefers-color-scheme"),
            "the desktop is not asked twice"
        );
    }

    #[test]
    fn a_file_that_will_not_open_is_named_and_explained() {
        let gone = io::Error::from(io::ErrorKind::NotFound);
        let note = cannot_open(Path::new("/a/long/scratch/path/missing.md"), &gone);
        assert_eq!(note, "Could not open missing.md: there is no such file.");
        let dir = tempfile::tempdir().unwrap();
        let blob = dir.path().join("blob.md");
        std::fs::write(&blob, [0xff, 0xfe, 0x00, 0x9f, 0x92, 0x96, 0xff]).unwrap();
        let note = cannot_open(&blob, &read(&blob).unwrap_err());
        assert!(
            note.starts_with("Could not open blob.md: this is not text"),
            "{note}"
        );
        assert!(!note.contains("os error"), "{note}");
        assert!(note.contains("Carrel reads"), "{note}");
    }

    #[test]
    fn only_a_web_address_is_sent_to_a_browser() {
        assert!(
            copied_note("https://example.org").ends_with("paste it into your browser to open it.")
        );
        assert!(copied_note("HTTP://example.org").contains("browser"));
        assert_eq!(
            copied_note("javascript:alert(1)"),
            "Copied javascript:alert(1)."
        );
        assert!(!copied_note("mailto:a@example.org").contains("browser"));
    }

    #[test]
    fn a_link_out_of_the_folder_names_where_it_really_goes() {
        let top = tempfile::tempdir().unwrap();
        let repo = top.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        std::fs::write(top.path().join("outside.md"), "# Out").unwrap();
        let path = repo.join("doc.md");
        let o = open(&path, "[x](../outside.md)", &repo);
        match link_action(&o, &repo, 0) {
            LinkAction::Open { path, outside, .. } => {
                assert!(outside);
                assert_eq!(path, top.path().join("outside.md").canonicalize().unwrap());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_byte_inside_a_character_lands_on_its_start_instead_of_panicking() {
        // Back keeps a raw byte; the document may have changed under it.
        let o = opened("a\u{e9} and more");
        assert_eq!(point_of(&o, 2), Some((0, 1)), "the start of the \u{e9}");
        assert_eq!(point_of(&o, 3), Some((0, 2)));
    }

    #[test]
    fn links_to_a_folder_and_to_this_page_say_what_they_are() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        let path = dir.path().join("doc.md");
        std::fs::write(&path, "x").unwrap();
        let o = open(
            &path,
            "# Top\n\n[d](docs/) [me](doc.md#top) [bad](<#a\u{202e}b>)\n",
            dir.path(),
        );
        match link_action(&o, dir.path(), 0) {
            LinkAction::Nowhere(why) => assert!(why.contains("is a folder"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            link_action(&o, dir.path(), 1),
            LinkAction::Jump(0),
            "no reload of the same page"
        );
        match link_action(&o, dir.path(), 2) {
            LinkAction::Nowhere(why) => assert!(!why.contains('\u{202e}'), "{why:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_report_with_no_text_under_the_probe_keeps_the_place() {
        assert_eq!(
            top_after(900, None, 640),
            900,
            "an image at the top is not the start"
        );
        assert_eq!(top_after(900, None, 0), 0, "scrolled to the very top is");
        assert_eq!(top_after(900, Some(120), 640), 120);
    }

    fn opened(src: &str) -> Opened {
        open(Path::new("/nowhere/doc.md"), src, Path::new("/nowhere"))
    }

    #[test]
    fn empty_binary_and_oversized_files_have_distinct_results() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.md");
        std::fs::write(&path, "").unwrap();
        let o = open(&path, &read(&path).unwrap(), dir.path());
        assert!(document_html(&o, false).contains("This document is empty."));
        std::fs::write(&path, [0, 1]).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(read(&path).unwrap_err().to_string().contains("16 MiB"));
        assert!(read(dir.path()).is_err());
    }

    #[test]
    fn the_page_allows_no_script_and_no_remote_load() {
        let html = document_html(&opened("# Hi"), false);
        assert!(html.contains("default-src 'none'"));
        assert!(!html.contains("script-src"));
        assert!(!html.contains("https:") && !html.contains("http:"));
    }

    /// Every doc byte that the page shows maps to a page point and back to
    /// itself — over multi-byte, astral and NUL text.
    #[test]
    fn bytes_and_page_points_round_trip() {
        let o = opened("# Café 🦀\n\n- one *två* three\n\n`x\u{0}y` and 猫 too\n");
        for seg in &o.page.segments {
            for (i, _) in o.doc.text[seg.start as usize..seg.end as usize].char_indices() {
                let at = seg.start + i as u32;
                let p = point_of(&o, at).unwrap();
                assert_eq!(byte_of(&o, p), Some(at), "byte {at} via {p:?}");
            }
        }
        // The crab is two UTF-16 units: an offset inside it lands on it.
        let crab = o.doc.text.find('🦀').unwrap() as u32;
        let (seg, off) = point_of(&o, crab).unwrap();
        assert_eq!(byte_of(&o, (seg, off + 1)), Some(crab));
    }

    #[test]
    fn long_unicode_runs_round_trip_across_index_boundaries() {
        let o = opened(&format!("Prefix *{}* suffix", "é😀猫".repeat(900)));
        for (i, segment) in o.page.segments.iter().enumerate() {
            let mut units = 0;
            for (byte, ch) in
                o.doc.text[segment.start as usize..segment.end as usize].char_indices()
            {
                let at = segment.start + byte as u32;
                assert_eq!(point_of(&o, at), Some((i as u32, units)));
                for inside in 0..ch.len_utf16() as u32 {
                    assert_eq!(byte_of(&o, (i as u32, units + inside)), Some(at));
                }
                units += ch.len_utf16() as u32;
            }
            assert_eq!(byte_of(&o, (i as u32, u32::MAX)), Some(segment.end));
        }
    }

    #[test]
    fn a_hit_spanning_blocks_is_one_range_and_a_gap_hit_is_none() {
        let o = opened("alpha beta\n\ngamma delta\n");
        let start = o.doc.text.find("beta").unwrap() as u32;
        let end = (o.doc.text.find("gamma").unwrap() + 5) as u32;
        let r = range_of(&o, &(start..end)).unwrap();
        assert_eq!(r, [0, 6, 1, 5]);
        // The separator between the two paragraphs alone is in no node.
        let gap = o.page.segments[0].end;
        assert_eq!(range_of(&o, &(gap..o.page.segments[1].start)), None);
    }

    #[test]
    fn search_hits_map_inside_tables_code_and_styles() {
        let o = opened(
            "| name | note |\n|---|---|\n| **bold** cell | x |\n\n```\nlet needle = 1;\n```\n",
        );
        for needle in ["bold", "cell", "needle"] {
            let m = carrel_core::search(&o.doc, needle, true);
            assert_eq!(m.len(), 1, "{needle}");
            let [s, so, e, eo] = range_of(&o, &m.ranges[0]).unwrap();
            assert_eq!(s, e, "{needle} is in one text node");
            let seg = &o.page.segments[s as usize];
            let text: Vec<u16> = o.doc.text[seg.start as usize..seg.end as usize]
                .encode_utf16()
                .collect();
            assert_eq!(
                String::from_utf16_lossy(&text[so as usize..eo as usize]),
                needle
            );
        }
    }

    #[test]
    fn links_copy_jump_open_or_say_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("doc.md");
        std::fs::write(dir.path().join("other.md"), "# x").unwrap();
        std::fs::write(dir.path().join("Note.md"), "# n").unwrap();
        let src = "# Setup\n\n[web](<https://example.org/a b>) [mail](mailto:a@b.c) \
                   [top](#setup) [gone](#nope) [other](other.md#x) [[Note]] \
                   [missing](absent.md) [up](../outside.md)";
        std::fs::write(&here, src).unwrap();
        std::fs::write(dir.path().parent().unwrap().join("outside.md"), "o").ok();
        let o = open(&here, src, dir.path());
        let act = |i| link_action(&o, dir.path(), i);
        assert_eq!(act(0), LinkAction::Copy("https://example.org/a b".into()));
        assert_eq!(act(1), LinkAction::Copy("mailto:a@b.c".into()));
        assert_eq!(act(2), LinkAction::Jump(0));
        assert!(matches!(act(3), LinkAction::Nowhere(m) if m.contains("#nope")));
        assert_eq!(
            act(4),
            LinkAction::Open {
                path: dir.path().join("other.md"),
                fragment: Some("x".into()),
                outside: false,
            }
        );
        assert!(
            matches!(act(5), LinkAction::Open { path, outside: false, .. } if path.ends_with("Note.md"))
        );
        assert!(matches!(act(6), LinkAction::Nowhere(m) if m.contains("absent.md")));
        if dir.path().parent().unwrap().join("outside.md").exists() {
            assert!(matches!(act(7), LinkAction::Open { outside: true, .. }));
        }
        assert!(matches!(act(99), LinkAction::Nowhere(_)));
    }

    #[test]
    fn links_follow_the_terminal_readers_rules() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("root");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("Shared.md"), "# s").unwrap();
        let long = format!("https://e.org/{}", "x".repeat(carrel_state::links::MAX_URL));
        let src = format!(
            "# Café\n\n[[../b/Shared]] [[../../far]] [[nobody]] [c](#caf%C3%A9) \
             [esc](https://e.org/&#27;[2Jx) [long]({long})"
        );
        let here = a.join("doc.md");
        std::fs::write(&here, &src).unwrap();
        let o = open(&here, &src, &root);
        let act = |i| link_action(&o, &root, i);
        // A note elsewhere in the folder being read, not only beside this one.
        assert!(
            matches!(act(0), LinkAction::Open { ref path, outside: false, .. } if path.ends_with("b/Shared.md")),
            "{:?}",
            act(0)
        );
        // A name leading out of the folder is asked about, never looked for:
        // nothing exists there, and the question comes all the same.
        assert_eq!(
            act(1),
            LinkAction::Open {
                path: base.path().canonicalize().unwrap().join("far.md"),
                fragment: None,
                outside: true,
            }
        );
        assert!(matches!(act(2), LinkAction::Nowhere(m) if m.contains("nobody")));
        assert_eq!(act(3), LinkAction::Jump(0));
        // What reaches the clipboard is what the terminal would copy.
        assert_eq!(act(4), LinkAction::Copy("https://e.org/[2Jx".into()));
        assert!(matches!(act(5), LinkAction::Nowhere(m) if m.contains("too long")));
    }

    #[test]
    fn an_image_with_a_query_loads_as_it_does_on_github() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pic.png"), "png").unwrap();
        let src = "![p](pic.png?raw=true)";
        let o = open(&dir.path().join("doc.md"), src, dir.path());
        let uri = file_uri(&dir.path().canonicalize().unwrap().join("pic.png"));
        assert!(document_html(&o, false).contains(&format!("<img src=\"{uri}\"")));
    }

    #[test]
    fn progress_rounds_as_the_terminal_does() {
        assert_eq!(progress(4000, 0), "0% · 20 min left");
        assert_eq!(progress(4000, 360), "36% · 13 min left");
        assert_eq!(progress(300, 500), "50% · 1 min left");
        // Twelve seconds left, which rounding up called "1 min left".
        assert_eq!(progress(4000, 990), "99%");
        assert_eq!(progress(4000, 1000), "100% · the end");
        assert_eq!(progress(0, 0), "0%");
    }

    #[test]
    fn a_root_that_has_gone_lets_no_image_in() {
        let base = tempfile::tempdir().unwrap();
        std::fs::write(base.path().join("pic.png"), "png").unwrap();
        let gone = base.path().join("renamed-away");
        assert_eq!(image_source(base.path(), &gone, "pic.png"), None);
        assert!(image_source(base.path(), base.path(), "pic.png").is_some());
    }

    #[test]
    fn images_load_from_inside_the_folder_only() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("docs");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("cat one.png"), "png").unwrap();
        std::fs::write(base.path().join("far.png"), "png").unwrap();
        let src = "![cat](cat%20one.png)\n\n![far](../far.png)\n\n![web](https://x.org/a.png)\n\n![abs](/etc/hostname)";
        let o = open(&dir.join("doc.md"), src, &dir);
        let html = document_html(&o, false);
        let uri = file_uri(&dir.canonicalize().unwrap().join("cat one.png"));
        assert!(html.contains(&format!("<img src=\"{uri}\"")), "{html}");
        assert!(uri.ends_with("cat%20one.png"));
        assert_eq!(html.matches("<img").count(), 1, "{html}");
    }

    #[test]
    fn the_outline_lists_headings_and_finds_the_section_of_a_byte() {
        let o = opened("# One\n\ntext\n\n## Two\n\nmore\n");
        let h = outline(&o.doc);
        assert_eq!(
            h.iter()
                .map(|h| (h.level, h.title.as_str()))
                .collect::<Vec<_>>(),
            [(1, "One"), (2, "Two")]
        );
        let more = o.doc.text.find("more").unwrap() as u32;
        assert_eq!(section_row(&h, more), Some(1));
        assert_eq!(section_row(&h, 0), Some(0));
        assert_eq!(section_row(&[], 5), None);
    }

    #[test]
    fn hover_names_the_destination_on_one_line() {
        let o = opened("[a](https://x.org/\u{1b}[31m) [b](notes.md)");
        let a = link_destination(&o, 0).unwrap();
        assert!(
            !a.contains('\u{1b}') && a.ends_with("click to copy"),
            "{a:?}"
        );
        assert_eq!(link_destination(&o, 1).as_deref(), Some("notes.md"));
    }
}
