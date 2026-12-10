//! A passive HTML page of the document's reading blocks, and the segment
//! table that ties it back to [`Document::text`].
//!
//! Only the emitter writes markup; document text only ever becomes text
//! nodes. Every text node the page holds is one entry of
//! [`Page::segments`], in document order: a doc-byte range whose bytes ARE
//! that node's data. That is the whole of the GUI search mapping (design:
//! `2026-08-12-gui-search-mapping-design.md`, notes repo) — a search hit is
//! a doc-byte range, the browser's DOM range is a text-node offset pair,
//! and the table converts one to the other with no layout involved.
//!
//! Four HTML parser rules would quietly break that correspondence, and the
//! emitter defends against each:
//!
//! - The parser drops ONE newline directly after `<pre>`, so every `<pre>`
//!   is followed by a newline of its own to be dropped.
//! - A carriage return in text becomes a line feed, so `\r` is written as a
//!   character reference, which the parser keeps as written.
//! - Adjacent text merges into one node, so two contiguous runs with no tag
//!   between them extend one segment instead of starting two.
//! - A NUL becomes U+FFFD, so the emitter writes U+FFFD itself: both are one
//!   UTF-16 unit, and the page's lengths still match the segments'.
//!
//! What is decoration, not text — a list marker, a task box — is an
//! attribute painted by CSS generated content (`data-p`), which makes no
//! text node at all. Links carry no destination: an anchor's `href` is
//! `#carrel-link-<id>`, and the frontend resolves [`Document::links`] itself,
//! so a document cannot put an address in the page.
//!
//! Pure string building over the model: no UI dependency, no cells, no
//! pixels (discipline rules 1–3).

use std::fmt::Write as _;
use std::ops::Range;

use crate::{BlockIdx, Document, Inline, Marker, NodeKind, Style, TokenKind};

/// The emitted page and the text-node map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The body's content: block elements, no `<html>` or `<body>`.
    pub html: String,
    /// The doc-byte range of every text node, in document order. Sorted,
    /// non-overlapping, never empty.
    pub segments: Vec<Range<u32>>,
}

/// The `href` an anchor for link `id` carries: a fragment of the page
/// itself, which a frontend intercepts. Never a real destination.
#[must_use]
pub fn link_href(id: u32) -> String {
    format!("#carrel-link-{id}")
}

/// The inverse of [`link_href`]: the link a fragment names, if it is one.
#[must_use]
pub fn link_of_fragment(fragment: &str) -> Option<u32> {
    fragment.strip_prefix("carrel-link-")?.parse().ok()
}

struct Emitter<'a> {
    doc: &'a Document,
    /// The frontend's answer to "may this image be shown, and from where":
    /// `None` keeps the figure to its caption.
    image: &'a dyn Fn(&str) -> Option<String>,
    page: Page,
    /// The last thing written was text ending at this doc byte: a text run
    /// starting there would merge with it in the DOM.
    open_text: Option<u32>,
}

impl Emitter<'_> {
    fn tag(&mut self, markup: &str) {
        self.page.html.push_str(markup);
        self.open_text = None;
    }

    /// Doc text `range` as one text node (or the tail of the previous one).
    fn text(&mut self, range: Range<u32>) {
        if range.is_empty() {
            return;
        }
        let value = &self.doc.text[range.start as usize..range.end as usize];
        for ch in value.chars() {
            match ch {
                // A NUL is one UTF-16 unit and so is U+FFFD: the map holds.
                '\0' => self.page.html.push('\u{fffd}'),
                '&' => self.page.html.push_str("&amp;"),
                '<' => self.page.html.push_str("&lt;"),
                '>' => self.page.html.push_str("&gt;"),
                '\r' => self.page.html.push_str("&#13;"),
                _ => self.page.html.push(ch),
            }
        }
        match (self.open_text, self.page.segments.last_mut()) {
            (Some(end), Some(last)) if end == range.start => last.end = range.end,
            _ => self.page.segments.push(range.clone()),
        }
        self.open_text = Some(range.end);
    }

    /// `range` of a block with its inline styles and links.
    fn inlines(&mut self, inlines: &[Inline], range: Range<u32>) {
        const STYLES: [(Style, &str, &str); 6] = [
            (Style::EMPHASIS, "<em>", "</em>"),
            (Style::STRONG, "<strong>", "</strong>"),
            (Style::CODE, "<code>", "</code>"),
            (Style::STRIKETHROUGH, "<s>", "</s>"),
            (Style::SUPERSCRIPT, "<sup>", "</sup>"),
            (Style::SUBSCRIPT, "<sub>", "</sub>"),
        ];
        let mut pos = range.start;
        let first = inlines.partition_point(|run| run.doc.end <= range.start);
        for run in &inlines[first..] {
            if run.doc.start >= range.end {
                break;
            }
            let start = run.doc.start.max(range.start);
            let end = run.doc.end.min(range.end);
            if start >= end {
                continue;
            }
            self.text(pos..start);
            if let Some(link) = run.link {
                self.tag(&format!("<a href=\"{}\">", link_href(link.0)));
            }
            for &(style, open, _) in &STYLES {
                if run.style.contains(style) {
                    self.tag(open);
                }
            }
            self.text(start..end);
            for &(style, _, close) in STYLES.iter().rev() {
                if run.style.contains(style) {
                    self.tag(close);
                }
            }
            if run.link.is_some() {
                self.tag("</a>");
            }
            pos = end;
        }
        self.text(pos..range.end);
    }

    /// A code block's text with its syntax tokens as classed spans.
    fn tokens(&mut self, b: BlockIdx, range: Range<u32>) {
        let mut pos = range.start;
        for token in self.doc.tokens(b) {
            let start = token.doc.start.max(pos);
            let end = token.doc.end.min(range.end);
            if start >= end {
                continue;
            }
            self.text(pos..start);
            self.tag(&format!("<span class=\"t-{}\">", token_class(token.kind)));
            self.text(start..end);
            self.tag("</span>");
            pos = end;
        }
        self.text(pos..range.end);
    }

    fn table(&mut self, b: BlockIdx, cols: usize, starts: &[u32], end: u32) {
        let node = self.doc.node_for_block(b);
        self.tag(&format!("<table data-b=\"{}\">", b.0));
        let rows = starts.len() / cols.max(1);
        for row in 0..rows {
            let cell = if row == 0 { "th" } else { "td" };
            self.tag(if row == 0 { "<thead><tr>" } else { "<tr>" });
            for col in 0..cols {
                let i = row * cols + col;
                let from = starts[i];
                let to = starts.get(i + 1).copied().unwrap_or(end).max(from);
                // The padding the parse aligned with, the `\t` between cells
                // and the row's line end are layout, not cell content.
                let bytes = self.doc.text.as_bytes();
                let mut a = from as usize;
                let mut z = to as usize;
                while z > a && matches!(bytes[z - 1], b' ' | b'\t' | b'\n') {
                    z -= 1;
                }
                while a < z && bytes[a] == b' ' {
                    a += 1;
                }
                self.tag(&format!("<{cell}>"));
                self.inlines(&node.inlines, a as u32..z as u32);
                self.tag(&format!("</{cell}>"));
            }
            self.tag(if row == 0 { "</tr></thead>" } else { "</tr>" });
        }
        self.tag("</table>");
    }

    fn block(&mut self, b: BlockIdx, slugs: &[(crate::NodeId, String)]) {
        let node = self.doc.node_for_block(b);
        let mut attrs = format!(" data-b=\"{}\"", b.0);
        let mut style = String::new();
        if node.indent > 0 {
            let _ = write!(style, "--indent:{}", node.indent);
        }
        if node.quote_depth > 0 {
            let _ = write!(attrs, " data-q=\"{}\"", node.quote_depth);
            if !style.is_empty() {
                style.push(';');
            }
            let _ = write!(style, "--quote:{}", node.quote_depth);
            // Where each bar stands, innermost three: a quote inside a list
            // item hangs at the item's indent, not at the margin.
            let cols = &node.quote_cols[node.quote_cols.len().saturating_sub(3)..];
            for (i, col) in cols.iter().enumerate() {
                let _ = write!(style, ";--b{}:{col}", i + 1);
            }
        }
        if let Some(kind) = node.alert {
            let _ = write!(attrs, " data-alert=\"{}\"", kind.label().to_lowercase());
        }
        if let Some(prefix) = &node.prefix {
            let shown = match (prefix.task, &prefix.marker) {
                // The text forms, not the emoji: VS15 asks for it.
                (Some(true), _) => "\u{2611}\u{fe0e}".to_string(),
                (Some(false), _) => "\u{2610}\u{fe0e}".to_string(),
                // A list's `- ` is drawn as a dot. Any other marker text is
                // shown as it is: a number, or a footnote's `[^1]: `, which
                // rides on a bullet marker.
                (None, Marker::Bullet) if prefix.text.trim_end() == "-" => "\u{2022}".to_string(),
                (None, _) => prefix.text.trim_end().to_string(),
            };
            let _ = write!(attrs, " data-p=\"{}\"", attr(&shown));
            if !style.is_empty() {
                style.push(';');
            }
            let _ = write!(style, "--pw:{}", prefix.width);
        }
        if !style.is_empty() {
            let _ = write!(attrs, " style=\"{style}\"");
        }
        let range = node.doc.clone();
        match &node.kind {
            NodeKind::Heading { level } => {
                let h = level.clamp(&1, &6);
                let id = slugs
                    .binary_search_by_key(&node.id.0, |(id, _)| id.0)
                    .ok()
                    .map(|i| &slugs[i])
                    .map(|(_, slug)| format!(" id=\"{}\"", attr(slug)))
                    .unwrap_or_default();
                self.tag(&format!("<h{h}{id}{attrs}>"));
                self.inlines(&node.inlines, range);
                self.tag(&format!("</h{h}>"));
            }
            NodeKind::CodeBlock { lang } => {
                let lang = lang
                    .as_deref()
                    .map(|l| format!(" data-lang=\"{}\"", attr(l)))
                    .unwrap_or_default();
                // The newline after `<pre>` is the one the parser drops.
                self.tag(&format!("<pre class=\"code\"{lang}{attrs}>\n"));
                self.tokens(b, range);
                self.tag("</pre>");
            }
            NodeKind::Math | NodeKind::Metadata { .. } => {
                let class = if node.kind == NodeKind::Math {
                    "math"
                } else {
                    "meta"
                };
                self.tag(&format!("<pre class=\"{class}\"{attrs}>\n"));
                self.text(range);
                self.tag("</pre>");
            }
            NodeKind::Table { cols, cell_starts } => {
                let (cols, starts) = (cols.len(), cell_starts.clone());
                self.table(b, cols, &starts, range.end);
            }
            NodeKind::Rule => self.tag(&format!("<hr{attrs}>")),
            NodeKind::Image { url } => {
                // The caption is the alt text, which is the node's doc text.
                // The source is whatever the frontend vouched for, if anything:
                // the core never decides what a document may load.
                let img = (self.image)(url)
                    .map(|src| format!("<img src=\"{}\" alt=\"\">", attr(&src)))
                    .unwrap_or_default();
                self.tag(&format!("<figure{attrs}>{img}<figcaption>"));
                self.text(range);
                self.tag("</figcaption></figure>");
            }
            NodeKind::AlertLabel { .. } => {
                self.tag(&format!("<p class=\"alert-label\"{attrs}>"));
                self.inlines(&node.inlines, range);
                self.tag("</p>");
            }
            kind => {
                let class = match kind {
                    NodeKind::Item => " class=\"item\"",
                    NodeKind::DefTerm => " class=\"dt\"",
                    NodeKind::DefDetails => " class=\"dd\"",
                    _ => "",
                };
                self.tag(&format!("<p{class}{attrs}>"));
                self.inlines(&node.inlines, range);
                self.tag("</p>");
            }
        }
    }
}

/// An attribute value: quoted with `"`, so `"` and `&` are escaped, and
/// `<` too, for anything that reads it back as markup.
fn attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '\0' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}

/// The CSS class suffix for a token: the frontend's stylesheet maps it to
/// a colour (discipline rule 3: the core names scopes, never colours).
fn token_class(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Keyword => "keyword",
        TokenKind::String => "string",
        TokenKind::Comment => "comment",
        TokenKind::Number => "number",
        TokenKind::Function => "function",
        TokenKind::Type => "type",
        TokenKind::Punctuation => "punctuation",
        TokenKind::Inserted => "inserted",
        TokenKind::Deleted => "deleted",
        TokenKind::Meta => "meta",
        TokenKind::InsertedWord => "inserted-word",
        TokenKind::DeletedWord => "deleted-word",
        TokenKind::Plain => "plain",
    }
}

/// The reading page for `doc`, with its segment table. No image is shown.
#[must_use]
pub fn page(doc: &Document) -> Page {
    page_with(doc, &|_| None)
}

/// [`page`], with `image` asked for each image's source: given the URL as
/// written, it answers with the `src` to load, or `None` for caption only.
#[must_use]
pub fn page_with(doc: &Document, image: &dyn Fn(&str) -> Option<String>) -> Page {
    let slugs = doc.heading_slugs();
    let mut out = Emitter {
        doc,
        image,
        page: Page::default(),
        open_text: None,
    };
    for b in 0..doc.block_count() {
        out.block(BlockIdx(b as u32), &slugs);
    }
    out.page
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text nodes an HTML parser builds from `html`, by the rules
    /// the module doc names: a newline straight after `<pre>` is dropped,
    /// character references decode (the four the emitter writes), adjacent
    /// text is one node. Attributes are skipped whole.
    fn text_nodes(html: &str) -> Vec<String> {
        let mut nodes: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut rest = html;
        let mut after_pre = false;
        while !rest.is_empty() {
            if let Some(tail) = rest.strip_prefix('<') {
                let end = tail.find('>').expect("closed tag");
                let name = &tail[..end];
                // A tag ends the text node only if text follows a tag that
                // is an element boundary — every tag here is one.
                if !current.is_empty() {
                    nodes.push(std::mem::take(&mut current));
                }
                after_pre = name.starts_with("pre");
                rest = &tail[end + 1..];
                continue;
            }
            if after_pre && rest.starts_with('\n') {
                rest = &rest[1..];
                after_pre = false;
                continue;
            }
            after_pre = false;
            let entity = [
                ("&amp;", '&'),
                ("&lt;", '<'),
                ("&gt;", '>'),
                ("&#13;", '\r'),
            ]
            .into_iter()
            .find(|(e, _)| rest.starts_with(e));
            if let Some((e, ch)) = entity {
                current.push(ch);
                rest = &rest[e.len()..];
            } else {
                let ch = rest.chars().next().expect("not empty");
                assert_ne!(ch, '&', "an entity the emitter does not write: {rest:?}");
                current.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
        if !current.is_empty() {
            nodes.push(current);
        }
        nodes
    }

    /// The invariant the GUI's search mapping stands on: text node `i` IS
    /// segment `i` of the doc text, for every construct in the corpus.
    fn assert_mapped(source: &str) {
        let doc = Document::parse(source);
        let page = page(&doc);
        let nodes = text_nodes(&page.html);
        let expected: Vec<String> = page
            .segments
            .iter()
            .map(|r| doc.text[r.start as usize..r.end as usize].replace('\0', "\u{fffd}"))
            .collect();
        assert_eq!(nodes, expected, "{source:?}\n{}", page.html);
        for w in page.segments.windows(2) {
            assert!(w[0].end <= w[1].start, "sorted: {:?}", page.segments);
        }
        assert!(page.segments.iter().all(|r| !r.is_empty()));
    }

    #[test]
    fn a_footnote_definition_wears_its_label_not_a_bullet() {
        let doc = Document::parse("Claim.[^1]\n\n[^1]: The note.\n\n- item\n");
        let html = page(&doc).html;
        assert!(html.contains("data-p=\"[^1]:\""), "{html}");
        assert!(
            html.contains("data-p=\"\u{2022}\""),
            "a plain bullet is still a dot: {html}"
        );
    }

    #[test]
    fn every_text_node_is_its_segment_of_the_document() {
        assert_mapped("# Café\n\n**猫** and `<script> &`\n\n[read](https://example.org)");
        assert_mapped("- one\n- two *three*\n  - nested\n\n1. first\n2. second\n");
        assert_mapped("- [x] done\n- [ ] not yet\n");
        assert_mapped("> quoted *text*\n>\n> > deeper\n");
        assert_mapped("> [!NOTE]\n> careful\n");
        assert_mapped("```rust\nfn main() { let x = \"s\"; }\n```\n");
        assert_mapped("```\n\nstarts with a blank line\n```\n");
        assert_mapped("| a | b |\n|---|---|\n| **x** | y z |\n| | last |\n");
        assert_mapped("---\ntitle: T\ntags: [a, b]\n---\n\nbody\n");
        assert_mapped("$$\nx^2 + y\n$$\n\ninline $a$ math\n");
        assert_mapped("term\n: definition\n");
        assert_mapped("![alt *text*](pic.png)\n\n---\n\nafter");
        assert_mapped("x^2^ and H~2~O, ~~gone~~, [[wiki|label]]");
        assert_mapped("a\u{0}b and a carriage\rreturn");
        assert_mapped("hard  \nbreak\\\nand soft\nbreak");
    }

    #[test]
    fn each_heading_and_styled_cell_keeps_its_own_markup() {
        let src =
            "# Heading\n\n|a|b|\n|---|---|\n|*one*|**two**|\n|**three**|*four*|\n\n# Heading\n";
        let html = page(&Document::parse(src)).html;
        assert!(html.contains("<h1 id=\"heading\""));
        assert!(html.contains("<h1 id=\"heading-1\""));
        for cell in [
            "<em>one</em>",
            "<strong>two</strong>",
            "<strong>three</strong>",
            "<em>four</em>",
        ] {
            assert!(html.contains(&format!("<td>{cell}</td>")), "{html}");
        }
        assert_mapped(src);
    }

    #[test]
    fn only_emitter_markup_reaches_the_page() {
        let doc =
            Document::parse("# Café\n\n**猫** and `<script> &`\n\n[read](https://example.org)");
        let html = page(&doc).html;
        assert!(
            html.contains("<h1 id=\"café\" data-b=\"0\">Café</h1>"),
            "{html}"
        );
        assert!(html.contains("<strong>猫</strong>"));
        assert!(html.contains("&lt;script&gt; &amp;"));
        assert!(html.contains("read") && !html.contains("example.org"));
        assert!(html.contains("href=\"#carrel-link-0\""));
    }

    #[test]
    fn hostile_attributes_stay_attributes() {
        let doc = Document::parse("```x\" onload=\"y\n1\n```\n\n![a](\"><img src=x>)");
        let html = page(&doc).html;
        assert!(!html.contains("\" onload"), "{html}");
        assert!(!html.contains("<img"), "{html}");
    }

    #[test]
    fn an_image_loads_only_what_the_frontend_vouches_for() {
        let doc = Document::parse("![a cat](cat.png)\n\n![far](../far.png)");
        let page = page_with(&doc, &|url| {
            (url == "cat.png").then(|| "file:///d/cat.png".into())
        });
        assert!(
            page.html
                .contains("<img src=\"file:///d/cat.png\" alt=\"\">"),
            "{}",
            page.html
        );
        assert_eq!(page.html.matches("<img").count(), 1, "{}", page.html);
        assert!(page.html.contains("<figcaption>far</figcaption>"));
    }

    #[test]
    fn a_link_fragment_round_trips() {
        assert_eq!(link_of_fragment(&link_href(7)[1..]), Some(7));
        assert_eq!(link_of_fragment("setup"), None);
        assert_eq!(link_of_fragment("carrel-link-x"), None);
    }
}
