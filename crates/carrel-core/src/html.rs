//! A passive HTML fragment of the document's reading blocks. Only the
//! emitter writes markup. Document text and list prefixes are text nodes.

use crate::{BlockIdx, Document, NodeKind, Style};

fn text(html: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '\0' => html.push('\u{fffd}'),
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            _ => html.push(ch),
        }
    }
}

/// Render headings, inline styles and preformatted blocks for a reading view.
#[must_use]
pub fn fragment(doc: &Document) -> String {
    let mut html = String::new();
    for b in 0..doc.block_count() {
        let node = doc.node_for_block(BlockIdx(b as u32));
        let tag = match &node.kind {
            NodeKind::Heading { level } => {
                ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(level.clamp(&1, &6) - 1)]
            }
            NodeKind::CodeBlock { .. }
            | NodeKind::Table { .. }
            | NodeKind::Metadata { .. }
            | NodeKind::Math => "pre",
            NodeKind::Rule => {
                html.push_str("<hr>");
                continue;
            }
            _ => "p",
        };
        html.push('<');
        html.push_str(tag);
        html.push('>');
        if let Some(prefix) = &node.prefix {
            text(&mut html, &prefix.text);
        }
        let mut pos = node.doc.start;
        let styles = [
            (Style::EMPHASIS, "<em>", "</em>"),
            (Style::STRONG, "<strong>", "</strong>"),
            (Style::CODE, "<code>", "</code>"),
            (Style::STRIKETHROUGH, "<s>", "</s>"),
            (Style::SUPERSCRIPT, "<sup>", "</sup>"),
            (Style::SUBSCRIPT, "<sub>", "</sub>"),
        ];
        for run in &node.inlines {
            text(&mut html, &doc.text[pos as usize..run.doc.start as usize]);
            for &(style, open, _) in &styles {
                if run.style.contains(style) {
                    html.push_str(open);
                }
            }
            text(
                &mut html,
                &doc.text[run.doc.start as usize..run.doc.end as usize],
            );
            for &(style, _, close) in styles.iter().rev() {
                if run.style.contains(style) {
                    html.push_str(close);
                }
            }
            pos = run.doc.end;
        }
        text(&mut html, &doc.text[pos as usize..node.doc.end as usize]);
        html.push_str("</");
        html.push_str(tag);
        html.push('>');
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nul_in_document_text_preserves_the_rest_of_the_page() {
        let mut html = String::new();
        text(&mut html, "before\0after");
        assert_eq!(html, "before�after");
    }

    #[test]
    fn only_emitter_markup_reaches_the_page() {
        let doc =
            Document::parse("# Café\n\n**猫** and `<script> &`\n\n[read](https://example.org)");
        let html = fragment(&doc);
        assert!(html.contains("<h1>Café</h1>"));
        assert!(html.contains("<strong>猫</strong>"));
        assert!(html.contains("&lt;script&gt; &amp;"));
        assert!(html.contains("read") && !html.contains("example.org"));
    }
}
