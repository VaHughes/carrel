//! The paint loop. Rows in, cells out.
//!
//! **Never uses `Paragraph` or `Wrap`.** Three open ratatui panics are
//! reachable from markdown through that path — #2679 (double-width graphemes),
//! #2695 (a `Buffer::diff` regression introduced *in* 0.30.2), #925 (ZWJ) — its
//! scroll offset is `u16` so it cannot address past row 65,535, and it re-wraps
//! from the top every frame. We own wrapping already, so rows go straight into
//! the `Buffer`.
//!
//! # Paint order, which is not arbitrary
//!
//! 1. quote bars — every row
//! 2. prefix — first row of the block only
//! 3. text — split by inline style runs
//! 4. highlights — LAST, as style repainted over cell rects
//!
//! Step 4 must come last and must be `set_style`, never span splitting:
//! `architecture.md` §8 item 16.

use std::borrow::Cow;
use std::fmt::Write as _;

use carrel_core::{BlockIdx, Node, NodeKind, Row, RowKind, cols_for_doc_range, display_width};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use std::collections::HashMap;

use ratatui_image::StatefulImage;
use ratatui_image::protocol::StatefulProtocol;

use crate::action::{Action, Targets, Zone};

/// What one frame records for the passes that run after it.
///
/// The OSC 8 spans and the click targets are gathered by the same paint, at
/// the same moment, from the same coordinates — so they travel together
/// rather than as two more parameters on every painter.
#[derive(Debug, Default)]
pub struct Painted {
    pub links: Vec<OscLink>,
    pub targets: Targets,
    /// The hyperlinks the terminal already holds, and the frame size they
    /// were sent at: the pass is skipped while a frame's links are these.
    /// `None` after anything that makes the terminal redraw every cell,
    /// which drops the wrappers. Not reset by a paint.
    pub sent: Option<(Vec<OscLink>, (u16, u16))>,
}

/// Click-target layers. A pane painted over the document must take the click
/// the document would otherwise have taken, so the number rises with the
/// paint order rather than being chosen per widget.
const Z_DOC: u8 = 0;
const Z_CHROME: u8 = 1;
/// The scrim: with a pane up, the whole frame under it answers
/// [`Action::PaneClose`], above the document and the chrome it covers and
/// below the pane itself. A click beside a pane is used up closing it.
const Z_SCRIM: u8 = 2;
const Z_OVERLAY: u8 = 3;
/// A menu is the last thing opened and sits over everything, including a
/// pane. `Targets::covered_at(.., Z_MENU)` is therefore the frontend's
/// question "was that click inside the open menu" — asked of the painter,
/// never re-derived from the geometry.
pub const Z_MENU: u8 = 4;

/// What ends a row the core cut inside a run with no break in it
/// (`RowKind::Text::split`). The curved arrow is the conventional "this
/// line continues" mark; it is one cell everywhere (East Asian Width N).
pub const SPLIT_MARK: &str = "↩";
use crate::app::{App, Mode, Pane, Screen};

/// A visible link span, for the OSC 8 post-draw pass in `main.rs`.
///
/// ratatui 0.30 has no hyperlink support, so after each frame the visible
/// link text is re-emitted wrapped in `ESC ] 8`. Terminals without OSC 8
/// ignore it — that is the graceful degradation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OscLink {
    pub x: u16,
    pub y: u16,
    /// How many cells the span covers on its row.
    pub w: u16,
    /// What those cells hold, read back off the buffer by `settle_links`.
    ///
    /// Never copied from the document: this pass writes to the terminal
    /// beside ratatui, and ratatui's cells refuse things a copy would carry
    /// — the bidi overrides and isolates, the zero-width characters, every
    /// control. A second filter here would be a second list to keep in step
    /// with the first; the cells cannot disagree with themselves.
    pub text: String,
    /// The destination, already in the form the sequence may carry
    /// ([`crate::ansi::osc8_target`]).
    pub url: String,
    /// The style the cell was actually painted with, read back off the
    /// buffer by `settle_links` once every painter has had its say.
    ///
    /// The pass repaints these cells, so it has to know what they look like.
    /// It used to hard-code one colour — carrel's own amber — which meant
    /// every link in **15 of the 17 palettes** was repainted in the wrong
    /// colour immediately after being painted in the right one, and any
    /// modifier a later pass added (hover, now) was wiped.
    pub style: Style,
}
use crate::home::{Home, HomeMode};
use crate::theme;

pub fn draw(frame: &mut Frame, app: &App) {
    draw_with_links(frame, app, &mut Vec::new());
}

/// Draw, collecting visible link spans for the OSC 8 pass.
pub fn draw_with_links(frame: &mut Frame, app: &App, links: &mut Vec<OscLink>) {
    let mut painted = Painted::default();
    draw_full(frame, app, &mut painted, &mut HashMap::new());
    std::mem::swap(links, &mut painted.links);
}

/// Declare the real column width of emoji-presentation cells, so ratatui's
/// diff skips their trailing column instead of emitting it.
///
/// ratatui 0.30.2's diff has a VS16 special case that yields the trailing cell
/// of an emoji **immediately after** the emoji itself, and
/// `CrosstermBackend::draw` only emits a `MoveTo` when the next cell is not
/// `x + 1`. So in any terminal that gives the emoji its two columns — ghostty
/// and foot both do — that trailing write lands one column late, and every
/// cell in the rest of that contiguous run follows it, each overwriting its
/// right-hand neighbour: `automated` paints as `automatd`. It only shows up on
/// a fast scroll, because that is when whole rows change at once and the runs
/// are long enough to carry the drift past the next resync.
///
/// Upstream: ratatui#2651 is the bug, ratatui#2721 the fix (unmerged as of
/// 2026-08-22). **Delete this function when that lands** — it is a workaround,
/// not a design.
///
/// `ForcedWidth` makes the diff skip the trailing cell outright, which leaves
/// the following cell non-contiguous and forces the `MoveTo` that resyncs the
/// cursor. The skipped cell needs no clearing: it is the half the emoji glyph
/// is drawn over.
pub fn declare_wide_cells(frame: &mut Frame) {
    use ratatui::buffer::CellDiffOption;

    let area = frame.area();
    let buf = frame.buffer_mut();
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let Some(cell) = buf.cell_mut((x, y)) else {
                continue;
            };
            if !cell.symbol().contains('\u{FE0F}') {
                continue;
            }
            if let Some(w) = std::num::NonZeroU16::new(display_width(cell.symbol()))
                && w.get() > 1
            {
                cell.set_diff_option(CellDiffOption::ForcedWidth(w));
            }
        }
    }
}

/// Take out of every cell the characters that hide text
/// ([`carrel_core::hidden`]): tag characters and interlinear annotation
/// controls, a flag's own aside.
///
/// A tag character joins the cluster before it, so ratatui keeps it in that
/// cluster's cell and writes it to the terminal: a sentence spelled in them
/// rode along inside any word, on screen for software and for no reader.
/// Done here, on the finished buffer, because every painter writes cells
/// and nothing else does — the document's rows, a pane quoting a heading,
/// a file name in the list — so there is no painter to forget. An
/// annotation control is a cluster of its own with a cell of its own; that
/// cell is left blank, so nothing after it moves.
///
/// Before `settle_links`, which reads the cells back for the hyperlink
/// pass.
fn scrub_cells(frame: &mut Frame) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let Some(cell) = buf.cell_mut((x, y)) else {
                continue;
            };
            // Every hidden character is three or four bytes, led by EF or F3.
            let sym = cell.symbol();
            if sym.len() < 3 || !sym.bytes().any(|b| b == 0xEF || b == 0xF3) {
                continue;
            }
            if let std::borrow::Cow::Owned(clean) = carrel_core::hidden::strip(sym) {
                cell.set_symbol(if clean.is_empty() { " " } else { &clean });
            }
        }
    }
}

/// Draw with everything: link collection and ready-image protocols.
///
/// The protocol map is the ONLY place `ratatui-image` state reaches painting;
/// `app` carries plain dimensions and nothing else.
#[allow(clippy::implicit_hasher)] // an internal map, never a generic API
pub fn draw_full(
    frame: &mut Frame,
    app: &App,
    painted: &mut Painted,
    images: &mut HashMap<carrel_core::BlockIdx, StatefulProtocol>,
) {
    draw_frame(frame, app, painted, images);
    // The screens `draw_frame` returns from early paint cells too. Where it
    // ran to the end the cells are clean already and this finds nothing.
    scrub_cells(frame);
}

fn draw_frame(
    frame: &mut Frame,
    app: &App,
    painted: &mut Painted,
    images: &mut HashMap<carrel_core::BlockIdx, StatefulProtocol>,
) {
    painted.links.clear();
    // Cleared with the links, and for the same reason: what this frame does
    // not paint, this frame cannot be asked to click.
    painted.targets.clear();
    // A resize can briefly report an empty viewport. There is no cell to
    // paint, even for the small-window message or a modal's close button.
    if frame.area().is_empty() {
        return;
    }
    if paint_tiny_modal(frame, app, &mut painted.targets) {
        return;
    }
    if app.lightbox.is_some() {
        paint_lightbox(frame, app, &mut painted.targets, images);
        return;
    }
    if (app.notes.pane.is_some() || app.notes.draft.is_some())
        && (frame.area().width < 12 || frame.area().height < 5)
    {
        crate::annotation_render::paint(frame, app, &mut painted.targets);
        return;
    }
    if let Screen::Home(h) = &app.screen {
        let area = frame.area();
        if area.width < 2 || area.height < 3 {
            frame.buffer_mut().set_stringn(
                0,
                0,
                "carrel: window too small",
                area.width as usize,
                theme::status(),
            );
            return;
        }
        frame.buffer_mut().set_style(area, theme::body());
        draw_home(frame, app, h, &mut painted.targets);
        paint_pane(frame, app, &mut painted.targets);
        paint_scrim(frame, app, &mut painted.targets);
        paint_menu(frame, app, &mut painted.targets);
        blank_wide_cells_under_overlays(frame, &painted.targets);
        paint_hover(frame, app, &painted.targets);
        scrub_cells(frame);
        settle_links(frame, painted);
        return;
    }

    let area = frame.area();
    if area.width < 2 || area.height < 2 {
        frame.buffer_mut().set_stringn(
            0,
            0,
            "carrel: window too small",
            area.width as usize,
            theme::status(),
        );
        return;
    }

    // A themed page paints its own background; `terminal` inherits.
    frame.buffer_mut().set_style(area, theme::body());

    // Derived from the SAME function the layout width came from, or paint and
    // wrapping would disagree about how much room the text has.
    let (_tw, bw, th) = App::text_size(
        area.width,
        area.height,
        app.hints,
        app.band(),
        app.max_width,
        app.gutter_w(),
    );
    // The FULL text area, not the measure column: `paint_rows` gives each
    // block its own column inside it, so a table may be wider than prose
    // without being clipped. Prose lands at `text_x`, the same function
    // `doc_span_at` hit-tests against — and the top edge comes through
    // `text_y` for exactly the same reason, so a click cannot resolve to a
    // different byte than the one under the pointer.
    let text = Rect::new(App::side_pad(area.width), app.text_y(), bw, th);
    // The bar keeps the true right edge but aligns its track with the text
    // rows, so thumb geometry and the drag hit-test share one coordinate.
    let bar = Rect::new(area.width.saturating_sub(1), app.text_y(), 1, th);
    let status_y = area
        .height
        .saturating_sub(if App::show_hints(area.height, app.hints) {
            2
        } else {
            1
        });
    let status = Rect::new(0, status_y, area.width, 1);

    paint_margin_outline(frame, app, text);
    paint_rows(frame, app, text, painted, images);
    paint_scrollbar(frame, app, bar);
    paint_status(frame, app, status, &mut painted.targets);
    paint_breadcrumb(frame, app, text, &mut painted.targets);
    if App::show_hints(area.height, app.hints) {
        paint_footer(
            frame,
            app,
            Rect::new(0, area.height.saturating_sub(1), area.width, 1),
            &mut painted.targets,
        );
    }
    paint_pane(frame, app, &mut painted.targets);
    paint_scrim(frame, app, &mut painted.targets);
    // Last, and therefore on top of everything it was opened over.
    paint_peek(frame, app, &mut painted.targets);
    paint_menu(frame, app, &mut painted.targets);
    blank_wide_cells_under_overlays(frame, &painted.targets);
    paint_hover(frame, app, &painted.targets);
    scrub_cells(frame);
    settle_links(frame, painted);
}

/// Blank a wide character that an overlay's left edge cuts in half.
///
/// A box drawn from column `x` writes its border into `x`, but a CJK
/// character or emoji that STARTS at `x - 1` still claims both columns. The
/// terminal draws it over the border, and when the character itself did not
/// change, ratatui's diff skips the cell after it — so the `│` was never
/// even sent, and the menu or pane lost its left edge on that row. A space
/// in its place is what every terminal multiplexer shows for half a glyph.
fn blank_wide_cells_under_overlays(frame: &mut Frame, targets: &Targets) {
    let buf = frame.buffer_mut();
    for t in targets.as_slice() {
        if t.action != Action::Absorb || t.z < Z_OVERLAY || t.zone.x == 0 {
            continue;
        }
        let x = t.zone.x - 1;
        for y in t.zone.y..t.zone.y.saturating_add(t.zone.h) {
            if let Some(cell) = buf.cell_mut((x, y))
                && display_width(cell.symbol()) > 1
            {
                cell.set_symbol(" ");
            }
        }
    }
}

/// The one pane that owns the screen, and nothing under it.
///
/// Dispatched on [`App::pane`] — the same answer `key_action` routes the
/// keys by — so the pane on top is by construction the pane the keys reach.
/// This used to paint every pane whose field was set, in an order of its
/// own (info last), while the keys went by a different order (help first):
/// `I` then `h` drew the info card over the sheet that was typing.
fn paint_pane(frame: &mut Frame, app: &App, targets: &mut Targets) {
    match app.pane() {
        Some(Pane::Help) => paint_help(frame, app, targets),
        Some(Pane::Outline) => paint_outline(frame, app, targets),
        Some(Pane::Backlinks) => paint_backlinks(frame, app, targets),
        Some(Pane::Forward) => paint_forward(frame, app, targets),
        Some(Pane::Marks) => paint_marks(frame, app, targets),
        Some(Pane::Settings) => paint_settings(frame, app, targets),
        Some(Pane::Info) => paint_info(frame, app, targets),
        Some(Pane::Notes) => crate::annotation_render::paint(frame, app, targets),
        // Painted elsewhere: the lightbox owns the whole frame, the menu
        // goes on last, the prompt lives in the status row and the folder
        // dialog is part of the home screen.
        Some(Pane::Lightbox | Pane::Menu | Pane::Search | Pane::Picker) | None => {}
    }
}

/// With a pane up, everything the pane does not cover closes it.
///
/// One target over the whole frame at [`Z_SCRIM`]: above the document, the
/// status row's chips, the trail, the breadcrumb and the scrollbar, below
/// the pane and its own footer chips. So a click beside a pane closes it
/// and does nothing else — the rule menus always had — and it is decided
/// here, by what this frame painted, rather than by a list of exceptions
/// in each event loop. The menu keeps its own rule (`menu_mouse`), and the
/// lightbox and the notes pane cover the frame themselves, so a scrim
/// under them is never what a click finds.
fn paint_scrim(frame: &Frame, app: &App, targets: &mut Targets) {
    if app.pane().is_some_and(|p| p != Pane::Menu) {
        let area = frame.area();
        targets.push(
            Action::PaneClose,
            Zone::new(area.x, area.y, area.width, area.height),
            Z_SCRIM,
        );
    }
}

/// The viewer gets the whole frame, so no inline graphics or links leak beneath it.
fn paint_lightbox(
    frame: &mut Frame,
    app: &App,
    targets: &mut Targets,
    images: &mut HashMap<BlockIdx, StatefulProtocol>,
) {
    let area = frame.area();
    frame.buffer_mut().set_style(area, theme::body());
    targets.push(
        Action::Absorb,
        Zone::new(area.x, area.y, area.width, area.height),
        Z_OVERLAY,
    );
    let Some(block) = app.lightbox else { return };
    let blocks = crate::images::image_blocks(&app.doc);
    let index = blocks.iter().position(|b| *b == block).unwrap_or(0);
    let node = app.doc.node_for_block(block);
    let NodeKind::Image { url } = &node.kind else {
        return;
    };
    let title = format!("Image {}/{}  {}", index + 1, blocks.len(), url);
    let outside = app.image_outside.get(&block);
    let button_rows = lightbox_buttons(
        outside.map(|_| Action::ImageAllow(block, app.image_plan)),
        area.width,
    );
    // Over a refused image, the question outranks everything else on this
    // screen: at least one row of it, then the row holding `[show]`, then
    // the title; the protocol line says nothing about a file not opened.
    let kind_rows = u16::from(outside.is_none() && area.height > 2);
    // Asking, the question wants two rows (where it leads, what it asks)
    // before the title or the rows after `[show]`'s get any.
    let want_body = if outside.is_some() { 2 } else { 1 };
    let buttons_take = u16::try_from(button_rows.len())
        .unwrap_or(u16::MAX)
        .min(area.height.saturating_sub(want_body + kind_rows).max(1))
        .min(area.height.saturating_sub(1 + kind_rows));
    let title_rows = u16::from(area.height > buttons_take + kind_rows + want_body);
    if title_rows > 0 {
        frame
            .buffer_mut()
            .set_stringn(0, 0, title, usize::from(area.width), theme::status());
    }
    let body = Rect::new(
        0,
        title_rows,
        area.width,
        area.height
            .saturating_sub(title_rows + buttons_take + kind_rows),
    );
    if body.height > 0 {
        if let Some(protocol) = images.get_mut(&block) {
            frame.render_stateful_widget(StatefulImage::new(), body, protocol);
        } else {
            let mut lines = lightbox_lines(app, block, url, body);
            let said = lines.len();
            lines.truncate(usize::from(body.height));
            for (i, line) in lines.iter().enumerate() {
                let y = body.y + u16::try_from(i).unwrap_or(u16::MAX);
                frame
                    .buffer_mut()
                    .set_stringn(0, y, line, usize::from(area.width), theme::dim());
            }
            if said < usize::from(body.height) {
                frame.buffer_mut().set_stringn(
                    0,
                    body.y + u16::try_from(said).unwrap_or(u16::MAX),
                    &app.doc.text[node.doc.start as usize..node.doc.end as usize],
                    usize::from(area.width),
                    theme::body(),
                );
            }
        }
    }
    if kind_rows > 0 {
        frame.buffer_mut().set_stringn(
            0,
            area.height - buttons_take - 1,
            app.image_kind.unwrap_or("image display unavailable"),
            usize::from(area.width),
            theme::dim(),
        );
    }
    let first = area.height - buttons_take;
    for (row, y) in button_rows.iter().zip(first..area.height) {
        for &(x, label, action) in row {
            let width = u16::try_from(label.len())
                .unwrap_or(u16::MAX)
                .min(area.width.saturating_sub(x));
            if width == 0 {
                continue;
            }
            frame
                .buffer_mut()
                .set_stringn(x, y, label, usize::from(width), theme::status());
            targets.push(action, Zone::new(x, y, width, 1), Z_OVERLAY + 1);
        }
    }
}

/// Why an image's address names no file to load, or `None` when it does.
fn no_image_file(app: &App, url: &str) -> Option<&'static str> {
    let dir = app.file.as_deref().and_then(std::path::Path::parent);
    if carrel_state::links::local_image(dir, url).is_some() {
        return None;
    }
    let remote = carrel_state::links::has_scheme(url) || url.starts_with("//");
    Some(if remote {
        "remote images are never fetched."
    } else if dir.is_none()
        && carrel_state::links::local_image(Some(std::path::Path::new(".")), url).is_some()
    {
        "a relative path needs a document file, and this one was piped in."
    } else {
        "this image names no file."
    })
}

/// What the lightbox says where no picture is, in rows of `body`'s width:
/// the question over a refused image, else why there is no picture.
fn lightbox_lines(app: &App, block: BlockIdx, url: &str, body: Rect) -> Vec<String> {
    if let Some(path) = app.image_outside.get(&block) {
        let where_ = crate::images::outside_where(url, path, app.library_root());
        return crate::images::outside_question(&where_, body.width, body.height);
    }
    let message = if let Some(error) = app.image_errors.get(&block) {
        format!("Cannot display image: {error}")
    } else if let Some(why) = no_image_file(app, url) {
        format!("Image unavailable: {why}")
    } else {
        "Loading image…".into()
    };
    // Wrapped, not cut: an error names its path first, and the edge took
    // the file name off the end of it.
    crate::images::wrap_cells(&message, body.width)
}

/// The lightbox's buttons, wrapped onto as many rows as `width` needs, each
/// as `(x, label, action)`: one row cut at the edge lost `[next]` at 30
/// columns. `[show]`, when the image is refused, comes first, since it is
/// what the screen is asking about.
fn lightbox_buttons(show: Option<Action>, width: u16) -> Vec<Vec<(u16, &'static str, Action)>> {
    let buttons = show.map(|a| ("[show]", a)).into_iter().chain([
        ("[close]", Action::Dismiss),
        ("[previous]", Action::ImageStep(-1)),
        ("[next]", Action::ImageStep(1)),
    ]);
    let mut rows: Vec<Vec<(u16, &'static str, Action)>> = vec![Vec::new()];
    let mut x = 0u16;
    for (label, action) in buttons {
        let w = u16::try_from(label.len()).unwrap_or(u16::MAX);
        if x > 0 && x.saturating_add(w) > width {
            rows.push(Vec::new());
            x = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push((x, label, action));
        }
        x = x.saturating_add(w).saturating_add(1);
    }
    rows
}

/// Light whatever this frame painted under the pointer.
///
/// Asked of THIS frame's registry, not remembered from the last one: a
/// scroll under a still pointer moves the highlight to whatever is there
/// now, and a target that stopped being painted stops being lit, both with
/// no bookkeeping anywhere.
///
/// A style repainted over a cell rect, never a span rewritten — the same
/// rule search highlights follow (architecture.md §8 item 16). It patches,
/// so the label keeps its own colour and only the surface changes.
///
/// Nothing is lit while a menu is open: the menu has its own lit row, and a
/// second highlight on the chrome behind it would say the chrome was still
/// live when it is not.
fn paint_hover(frame: &mut Frame, app: &App, targets: &Targets) {
    if app.menu.is_some() {
        return;
    }
    let Some((col, row)) = app.hover else { return };
    let Some(z) = targets.hoverable(col, row) else {
        return;
    };
    // Cell by cell, and only the cells where the button is what shows: a
    // link running under the edge of a pane lit the pane's own text.
    let buf = frame.buffer_mut();
    for y in z.y..z.y.saturating_add(z.h) {
        for x in z.x..z.x.saturating_add(z.w) {
            if targets.shows(z, x, y) {
                buf.set_style(Rect::new(x, y, 1, 1), theme::hover());
            }
        }
    }
}

/// Reconcile the OSC 8 list with what is actually on screen.
///
/// The hyperlink pass in `main.rs` paints from **coordinates**, not from the
/// buffer: it moves the cursor to where each link was collected and writes
/// the text again wrapped in `ESC ] 8`. So it has to be told two things that
/// only the finished frame knows, and both were once guessed at:
///
/// 1. **Which links are still visible.** A pane drawn over a link has
///    overwritten it in the buffer — and the OSC pass then put the glyphs
///    back, on top of the pane, in the pane's colours. Every overlay had
///    this; a context menu opens on prose every time, which is how it was
///    finally seen. The registry already knows which cells an overlay
///    claimed, so ask it.
/// 2. **What they look like.** The pass hard-coded one fg colour and an
///    underline, so a link was painted in the theme's colour and instantly
///    repainted in carrel's amber — wrong in 15 of the 17 palettes — and
///    the hover modifiers, added after `paint_row` ran, never survived.
///    Reading the cell back is exact by construction: it is literally what
///    is on screen.
/// 3. **What they say.** The pass copied the link text out of the document
///    through a filter of its own, which let through what the cells refuse:
///    bidi overrides and isolates, zero-width characters. So the one place
///    document text reaches the terminal beside ratatui was the one place a
///    link could be shown reordered. The cells' symbols are the text now,
///    and there is no filter left to fall out of step.
fn settle_links(frame: &mut Frame, painted: &mut Painted) {
    let Painted { links, targets, .. } = painted;
    links
        .retain(|l| !(l.x..l.x.saturating_add(l.w)).any(|x| targets.covered_at(x, l.y, Z_OVERLAY)));
    let buf = frame.buffer_mut();
    let collected = std::mem::take(links);
    for l in collected {
        read_back(buf, &l, links);
    }
}

/// Turn one collected span into what its cells hold: one [`OscLink`] per
/// run of cells painted alike, since the pass repaints a span in a single
/// style. A search match or a selection inside a link's text is a second
/// style in the middle of it, and one style for the whole span erased it.
///
/// Read as a terminal shows the row: a wide glyph owns the cell after it,
/// which the buffer keeps blank.
fn read_back(buf: &Buffer, link: &OscLink, out: &mut Vec<OscLink>) {
    let end = link.x.saturating_add(link.w);
    let mut at = link.x;
    let mut run: Option<OscLink> = None;
    while at < end {
        let Some(cell) = buf.cell((at, link.y)) else {
            break;
        };
        let sym = cell.symbol();
        // A glyph that would run past the span is left to ratatui's own
        // paint; printing it here would write over the cell beyond.
        let cells = carrel_core::display_width(sym).max(1);
        if cells > end - at {
            break;
        }
        let style = cell.style();
        if run.as_ref().is_none_or(|r| r.style != style) {
            out.extend(run.take());
            run = Some(OscLink {
                x: at,
                y: link.y,
                w: 0,
                text: String::new(),
                url: link.url.clone(),
                style,
            });
        }
        if let Some(r) = &mut run {
            r.text.push_str(sym);
            r.w += cells;
        }
        at += cells;
    }
    out.extend(run);
}

fn paint_tiny_modal(frame: &mut Frame, app: &App, targets: &mut Targets) -> bool {
    if let Some((name, close)) = app.blocked_pane() {
        small_panel(frame, targets, name, close);
        return true;
    }
    false
}

/// Where a pane may be drawn: the frame above the status row and the
/// footer ([`App::pane_rows`]), which keep `≡` and the lamp live while
/// the pane is up. [`App::blocked_pane`] asks the same height.
fn pane_area(frame: &Frame, app: &App) -> Rect {
    let a = frame.area();
    Rect::new(a.x, a.y, a.width, app.pane_rows().min(a.height))
}

/// Compact panes use the whole pane area, keeping their title and a way out.
/// Large windows retain the existing centered cards.
fn panel_rect(area: Rect, width: u16, height: u16) -> Rect {
    let (w, h) = crate::layout::panel_size(area.width, area.height, width, height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// A filtering pane's rectangle: placed where its UNFILTERED list would
/// put it, sized by what survives the filter. So the title row — where the
/// filter is typed — holds still while the matches change, as the home
/// folder dialog's input does. Centred by the current match count, the
/// outline's title jumped eight rows down the screen typing `inst`.
fn panel_rect_top(area: Rect, width: u16, full: u16, height: u16) -> Rect {
    let placed = panel_rect(area, width, full.max(height));
    Rect {
        height: panel_rect(area, width, height).height,
        ..placed
    }
}

fn panel_close(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    area: Rect,
    action: Action,
) {
    let x = area.right() - 3;
    buf.set_stringn(x, area.y, " × ", 3, theme::button());
    targets.push(action, Zone::new(x, area.y, 3, 1), Z_OVERLAY);
}

/// Even an unusably small modal must announce itself and offer a pointer exit.
fn small_panel(frame: &mut Frame, targets: &mut Targets, title: &str, close: Action) {
    let area = frame.area();
    if area.is_empty() {
        return;
    }
    targets.push(
        Action::Absorb,
        Zone::new(area.x, area.y, area.width, area.height),
        Z_MENU,
    );
    let buf = frame.buffer_mut();
    for y in area.y..area.bottom() {
        buf.set_stringn(
            area.x,
            y,
            " ".repeat(usize::from(area.width)),
            usize::from(area.width),
            theme::status(),
        );
    }
    let label = if area.width >= 7 { "[close]" } else { "×" };
    let w = display_width(label).min(area.width);
    let y = area.bottom() - 1;
    // One row: the button goes to the right end and the words stop a cell
    // short of it, rather than the button being painted over them.
    let (x, room) = if area.height == 1 {
        (
            area.right() - w,
            area.width.saturating_sub(w).saturating_sub(1),
        )
    } else {
        (area.x, area.width)
    };
    buf.set_stringn(
        area.x,
        area.y,
        format!("{title} needs room"),
        usize::from(room),
        theme::status(),
    );
    buf.set_stringn(x, y, label, usize::from(w), theme::button());
    targets.push(close, Zone::new(x, y, w, 1), Z_MENU);
}

/// The settings pane: every persisted preference, with its current value,
/// and the file they are written to.
///
/// Carrel had nine config keys and named the file in no menu row, no help
/// line and not in `--help` — only in the README, which is exactly the
/// place the reader this is for will never look. The menus could already
/// toggle four of them; what none of them showed was the value.
fn paint_settings(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(selected) = app.settings else {
        return;
    };
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 4 {
        small_panel(frame, targets, "settings", Action::SettingsToggle);
        return;
    }
    let rows = crate::app::settings_rows(app);
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = panel_rect(
        area,
        60,
        u16::try_from(rows.len())
            .unwrap_or(u16::MAX)
            .saturating_add(3),
    );
    let save_row = usize::from(h >= 10);
    let inner = usize::from(h.saturating_sub(2)).saturating_sub(save_row);
    let entries: Vec<_> = rows
        .iter()
        .map(|row| crate::layout::setting_lines(row, w - 2))
        .collect();
    if entries[selected].len() > inner {
        small_panel(frame, targets, "settings", Action::SettingsToggle);
        return;
    }
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);

    // The config file, named where a reader will actually meet it.
    let where_ = app.config_dir.as_deref().map_or_else(
        || "nowhere to save".to_string(),
        |d| d.join("config").display().to_string(),
    );

    let buf = frame.buffer_mut();
    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    buf.set_stringn(
        x,
        y,
        format!("┌ settings {bar}"),
        w as usize,
        theme::status(),
    );
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::SettingsToggle);

    // Truncated from the LEFT: the tail of a path is the part that
    // identifies it, and a right-truncated one shows a home directory and
    // hides the filename.
    let room = usize::from(w.saturating_sub(12));
    let shown = if where_.chars().count() > room && room > 1 {
        let skip = where_.chars().count() - (room - 1);
        format!("…{}", where_.chars().skip(skip).collect::<String>())
    } else {
        where_
    };
    if save_row > 0 {
        buf.set_stringn(
            x,
            y + h - 2,
            if app.setting_unsaved {
                format!("  not saved: cannot write {shown}")
            } else {
                format!("  saved in {shown}")
            },
            w as usize,
            theme::dim(),
        );
    }
    paint_pane_foot(buf, targets, app, Rect::new(x, y, w, h), "");

    paint_setting_entries(
        buf,
        targets,
        Rect::new(x + 1, y + 1, w - 2, u16::try_from(inner).unwrap_or(0)),
        &entries,
        selected,
    );
}

fn paint_setting_entries(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    area: Rect,
    entries: &[Vec<String>],
    selected: usize,
) {
    let mut first = selected;
    let mut used = entries[selected].len();
    while first > 0 && used + entries[first - 1].len() <= usize::from(area.height) {
        first -= 1;
        used += entries[first].len();
    }
    let mut y = area.y;
    for (index, lines) in entries.iter().enumerate().skip(first) {
        let height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        if height > area.bottom().saturating_sub(y) {
            break;
        }
        let style = if index == selected {
            theme::selected()
        } else {
            theme::status()
        };
        for line in lines {
            buf.set_stringn(
                area.x,
                y,
                " ".repeat(usize::from(area.width)),
                usize::from(area.width),
                style,
            );
            buf.set_stringn(area.x, y, line, usize::from(area.width), style);
            y += 1;
        }
        targets.push(
            Action::SettingsPickAt(index as u32),
            Zone::new(area.x, y - height, area.width, height),
            Z_OVERLAY,
        );
    }
}

/// Selected navigation entries borrow rows from their neighbors. Other entries
/// retain their distinguishing tail; an oversized selection ends with an ellipsis
/// and its tail rather than silently hiding the destination.
/// Which end of a row that does not fit is kept.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// A heading or a paragraph is named by how it begins.
    Start,
    /// A path is named by how it ends: the file, not the home directory.
    End,
    /// The first line is a path and the answer; what follows describes it
    /// and gives way first. A row keeps the whole path (its end, when even
    /// that is too long) and then as much of the rest as fits.
    Name,
}

fn paint_navigation_entries(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    area: Rect,
    entries: &[(String, Action)],
    selected: usize,
    keep: Keep,
) {
    if entries.is_empty() || area.height == 0 {
        return;
    }
    let selected = selected.min(entries.len() - 1);
    let width = area.width.saturating_sub(2).max(1);
    let fit = |text: &str| match keep {
        Keep::Start => crate::layout::head_text(text, width),
        Keep::End => crate::layout::tail_text(text, width),
        Keep::Name => {
            let name = text.lines().next().unwrap_or_default();
            if carrel_core::display_width(name) >= width {
                crate::layout::tail_text(name, width)
            } else {
                crate::layout::head_text(&text.replace('\n', " · "), width)
            }
        }
    };
    let mut lines: Vec<String> = entries[selected]
        .0
        .lines()
        .flat_map(|line| crate::layout::wrap_ui_text(line, width))
        .collect();
    if lines.is_empty() {
        lines.push(String::new());
    }
    // The selected entry opens out only over rows the others do not need.
    // Given every row it could fill, three long bookmarks in a three-row
    // list showed the selected one alone, and the other two never. A list
    // longer than the pane scrolls anyway: there it takes up to half.
    let room = usize::from(area.height);
    let others = entries.len() - 1;
    let cap = if others < room {
        room - others
    } else {
        (room / 2).max(1)
    };
    if lines.len() > cap {
        let kept = cap - 1;
        let last = match keep {
            // A label goes ON from its last whole row, so it is never shown
            // starting twice.
            Keep::Start => fit(&rest_of(&entries[selected].0, &lines[..kept])),
            // A path's last row is its END — the file, which is the point.
            Keep::End => fit(&entries[selected].0.replace('\n', " ")),
            // One row for all of it is the name; past the first rows, the
            // rest goes on like any label.
            Keep::Name if kept == 0 => fit(&entries[selected].0),
            Keep::Name => {
                crate::layout::head_text(&rest_of(&entries[selected].0, &lines[..kept]), width)
            }
        };
        lines.truncate(kept);
        lines.push(last);
    }
    let first = selected.saturating_sub(usize::from(area.height).saturating_sub(lines.len()));
    let mut y = area.y;
    for (index, (text, action)) in entries.iter().enumerate().skip(first) {
        let shown = if index == selected {
            lines.clone()
        } else {
            vec![match keep {
                Keep::Name => fit(text),
                _ => fit(&text.replace('\n', " · ")),
            }]
        };
        let height = u16::try_from(shown.len()).unwrap_or(u16::MAX);
        if height > area.bottom().saturating_sub(y) {
            break;
        }
        let style = if index == selected {
            theme::selected()
        } else {
            theme::status()
        };
        for (offset, line) in shown.iter().enumerate() {
            let marker = if index == selected && offset == 0 {
                "▸ "
            } else {
                "  "
            };
            buf.set_stringn(
                area.x,
                y,
                format!("{marker}{line}"),
                usize::from(area.width),
                style,
            );
            y += 1;
        }
        targets.push(
            *action,
            Zone::new(area.x, y - height, area.width, height),
            Z_OVERLAY,
        );
    }
}

/// `label` after what `shown` (its first wrapped rows) already shows,
/// whitespace collapsed. Taken from the label itself, not by joining the
/// remaining rows: a row cut inside a long token (a path, a URL) is not a
/// word break, and a joining space would invent one.
fn rest_of(label: &str, shown: &[String]) -> String {
    let mut skip: usize = shown
        .iter()
        .map(|l| l.chars().filter(|c| !c.is_whitespace()).count())
        .sum();
    let at = label
        .char_indices()
        .find(|&(_, c)| {
            if c.is_whitespace() {
                return false;
            }
            if skip == 0 {
                return true;
            }
            skip -= 1;
            false
        })
        .map_or(label.len(), |(i, _)| i);
    label[at..].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The bookmark list (`"`): every mark with its context line. Rows derive
/// from `App::marks` at every frame, so a mark toggled under the pane shows
/// immediately.
fn paint_marks(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(selected) = app.mark_list else {
        return;
    };
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "bookmarks", Action::MarkListToggle);
        return;
    }
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = panel_rect(
        area,
        64,
        u16::try_from(app.marks.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(4),
    );
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    buf.set_stringn(
        x,
        y,
        format!("┌ bookmarks {bar}"),
        w as usize,
        theme::status(),
    );
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::MarkListToggle);

    paint_pane_foot(
        buf,
        targets,
        app,
        Rect::new(x, y, w, h),
        &match app.marks.len() {
            1 => "1 bookmark".to_string(),
            n => format!("{n} bookmarks"),
        },
    );

    let entries: Vec<_> = app
        .marks
        .iter()
        .enumerate()
        .map(|(i, &at)| {
            let block = app.doc.block_at_doc(carrel_core::DocByte(at));
            (
                app.doc.block_text(block).trim().to_string(),
                Action::MarkListJumpAt(i as u32),
            )
        })
        .collect();
    paint_navigation_entries(
        buf,
        targets,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        &entries,
        selected,
        Keep::Start,
    );
}

/// The outline picker: headings indented by level, the selection styled,
/// the list window scrolled to keep the selection visible. Content derives
/// from the document every frame — nothing here can be stale.
/// The backlinks pane: which documents point at this one.
///
/// Same overlay shape as the outline picker — a centred box, a title, a
/// selected row — because it answers the same kind of question and a reader
/// should not have to learn two of them.
fn paint_backlinks(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(bl) = &app.backlinks else { return };
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "links here", Action::BacklinksToggle);
        return;
    }
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = panel_rect(
        area,
        64,
        u16::try_from(bl.rows.len() * 2)
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(4),
    );
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    buf.set_stringn(
        x,
        y,
        format!("┌ what links here {bar}"),
        w as usize,
        theme::status(),
    );
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::BacklinksToggle);

    let lead = if bl.done && bl.capped {
        // Not a count: the search stopped there with files still unread.
        format!("first {} found", bl.rows.len())
    } else if bl.done {
        format!("{} found", bl.rows.len())
    } else {
        "looking…".to_string()
    };
    paint_pane_foot(buf, targets, app, Rect::new(x, y, w, h), &lead);

    if bl.rows.is_empty() {
        let msg = if bl.done {
            "Nothing links to this document."
        } else {
            "Looking…"
        };
        buf.set_stringn(x + 2, y + 1, msg, w as usize - 2, theme::status());
        return;
    }

    let entries: Vec<_> = bl
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            // Relative to the folder searched: the whole path of a file
            // two folders away wrapped over two rows of the pane.
            let shown = bl
                .root
                .as_deref()
                .and_then(|root| row.path.strip_prefix(root).ok())
                .unwrap_or(&row.path);
            (
                format!("{}\n{}", shown.display(), row.line),
                Action::BacklinksOpenAt(i as u32),
            )
        })
        .collect();
    paint_navigation_entries(
        buf,
        targets,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        &entries,
        bl.selected,
        Keep::Name,
    );
}

/// The forward-links pane: what this document points at. The backlinks
/// pane's mirror — same overlay, same keys, the other direction.
fn paint_forward(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(pane) = &app.forward else { return };
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "links", Action::ForwardToggle);
        return;
    }
    let rect = panel_rect(
        area,
        64,
        u16::try_from(pane.rows.len() * 2)
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(4),
    );
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    buf.set_stringn(
        x,
        y,
        format!("┌ what this points at {bar}"),
        w as usize,
        theme::status(),
    );
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::ForwardToggle);

    paint_pane_foot(
        buf,
        targets,
        app,
        Rect::new(x, y, w, h),
        &format!("{} links", pane.rows.len()),
    );

    if pane.rows.is_empty() {
        buf.set_stringn(
            x + 2,
            y + 1,
            "This document has no links.",
            w as usize - 2,
            theme::status(),
        );
        return;
    }

    let entries: Vec<_> = pane
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let prefix = if row.target.is_some() {
                row.label.as_deref().unwrap_or("")
            } else {
                "⌾ never opened"
            };
            (
                format!("{prefix}\n{}", row.dest),
                Action::ForwardOpenAt(i as u32),
            )
        })
        .collect();
    paint_navigation_entries(
        buf,
        targets,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        &entries,
        pane.selected,
        Keep::End,
    );
}

/// The document-info card (`I`): what kind of document this is, derived
/// fresh every frame. Scroll moves the card while it is visible.
fn paint_info(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let lines = app.info_lines();
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "document", Action::InfoToggle);
        return;
    }
    let (w, h) = app.info_size();
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    buf.set_stringn(
        x,
        y,
        format!("┌ document {bar}"),
        w as usize,
        theme::status(),
    );
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::InfoToggle);

    paint_pane_foot(buf, targets, app, Rect::new(x, y, w, h), "");

    let inner = usize::from(h.saturating_sub(2));
    let first = app.info_scroll.min(lines.len().saturating_sub(inner));
    for (i, line) in lines.iter().skip(first).take(inner).enumerate() {
        buf.set_stringn(
            x + 1,
            y + 1 + u16::try_from(i).unwrap_or(0),
            line,
            usize::from(w - 2),
            theme::body(),
        );
    }
}

fn paint_outline(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(picker) = &app.outline else { return };
    let matches = app.outline_matches();
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "outline", Action::OutlineToggle);
        return;
    }
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = panel_rect_top(
        area,
        52,
        u16::try_from(app.headings().len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(3),
        u16::try_from(matches.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(3),
    );
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    let title = if picker.filter.is_empty() {
        format!("┌ outline {bar}")
    } else if display_width(&picker.filter) + 15 <= w {
        format!("┌ outline /{} {bar}", picker.filter)
    } else {
        format!(
            "/{}",
            crate::layout::tail_text(&picker.filter, w.saturating_sub(5))
        )
    };
    buf.set_stringn(x, y, title, w as usize, theme::status());
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::OutlineToggle);

    paint_pane_foot(buf, targets, app, Rect::new(x, y, w, h), "");

    let entries: Vec<_> = matches
        .iter()
        .enumerate()
        .map(|(i, block)| {
            let node = app.doc.node_for_block(*block);
            let level = match node.kind {
                NodeKind::Heading { level } => level,
                _ => 1,
            };
            let label = &app.doc.text[node.doc.start as usize..node.doc.end as usize];
            let indent = if w < 32 {
                0
            } else {
                usize::from(level.saturating_sub(1)) * 2
            };
            (
                format!("{}{label}", " ".repeat(indent)),
                Action::OutlineJumpAt(i as u32),
            )
        })
        .collect();
    paint_navigation_entries(
        buf,
        targets,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        &entries,
        picker.selected,
        Keep::Start,
    );
}

/// The key-binding sheet: a centred panel over the page. Content comes from
/// `keys::{READER_HELP, HOME_HELP}` — the drift test in keys.rs keeps those
/// tables honest, so this painter never lies either. Typing narrows the rows
/// through [`keymap::help_matching`]; the state's scroll saturates, and the
/// CLAMP against the sheet's length happens here, where the content lives.
fn paint_help(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let table = if app.is_home() {
        crate::keymap::HOME_HELP
    } else {
        crate::keymap::READER_HELP
    };
    let filter = app.help.as_ref().map_or("", |h| h.filter.as_str());
    let rows = crate::keymap::help_matching(table, filter);
    let area = pane_area(frame, app);
    if area.width < 12 || area.height < 3 {
        small_panel(frame, targets, "help", Action::Dismiss);
        return;
    }
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = panel_rect_top(
        area,
        52,
        u16::try_from(table.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(3),
        u16::try_from(rows.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .max(3),
    );
    targets.push(Action::Absorb, Zone::new(x, y, w, h), Z_OVERLAY);
    let buf = frame.buffer_mut();

    let blank = " ".repeat(w as usize);
    for py in y..y + h {
        buf.set_stringn(x, py, &blank, w as usize, theme::status());
    }
    let bar = "─".repeat(w as usize);
    let title = if filter.is_empty() {
        "┌ carrel — help".to_string()
    } else if display_width(filter) + 12 <= w {
        format!("┌ help /{filter}")
    } else {
        format!("/{}", crate::layout::tail_text(filter, w.saturating_sub(5)))
    };
    buf.set_stringn(x, y, format!("{title} {bar}"), w as usize, theme::status());
    panel_close(buf, targets, Rect::new(x, y, w, h), Action::Dismiss);

    paint_pane_foot(buf, targets, app, Rect::new(x, y, w, h), "");

    let inner_h = usize::from(h - 2);
    // Each painted line with the table row it belongs to, when that row
    // names a key that can be pressed for it.
    let mut lines: Vec<(String, bool, Option<u32>)> = Vec::new();
    for &r in &rows {
        let (key, desc, runs) = table[r];
        let heading = key == "§";
        let label = if heading {
            desc.to_string()
        } else if w >= 52 {
            // Two cells of indent, eighteen of key, one of gap: 21, leaving
            // 29 of the panel's 50 inner cells for the description. It was
            // three cells of indent, which left 28 — and the four rows
            // written to the documented limit of 29 each lost their last
            // letter ("back to the previous documen").
            format!("  {key:<18} {desc}")
        } else {
            format!("{key}  {desc}")
        };
        let run = (!heading && runs.is_some()).then(|| u32::try_from(r).unwrap_or(u32::MAX));
        if w >= 52 {
            lines.push((label, heading, run));
        } else {
            lines.extend(
                crate::layout::wrap_ui_text(&label, w - 2)
                    .into_iter()
                    .map(|line| (line, heading, run)),
            );
        }
    }
    let scroll = usize::from(app.help.as_ref().map_or(0, |h| h.scroll))
        .min(lines.len().saturating_sub(inner_h));
    for (i, (_, _, run)) in lines.iter().skip(scroll).take(inner_h).enumerate() {
        // The sheet is a list of things carrel does; a row that names a key
        // is a button for it. Registered over the row's own painted cells.
        if let Some(row) = run {
            targets.push(
                Action::HelpRun(*row),
                Zone::new(x + 1, y + 1 + u16::try_from(i).unwrap_or(0), w - 2, 1),
                Z_OVERLAY,
            );
        }
    }
    for (i, (line, heading, _)) in lines.iter().skip(scroll).take(inner_h).enumerate() {
        buf.set_stringn(
            x + 1,
            y + 1 + u16::try_from(i).unwrap_or(0),
            line,
            usize::from(w - 2),
            if *heading {
                theme::selected()
            } else {
                theme::status()
            },
        );
    }
    if lines.is_empty() {
        buf.set_stringn(x, y + 1, " no key matches that", w as usize, theme::dim());
    }
}

/// Paint a math block's art, returning the next free row, or `None` when this
/// block is not rendered math and should fall through to the ordinary paths.
fn paint_math(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    block: BlockIdx,
    skip: u32,
    mut y: u16,
) -> Option<u16> {
    let node = app.doc.node_for_block(block);
    let avail = area.width.saturating_sub(node.indent);
    let form = app.math_form(block, avail);
    if form == crate::app::MathForm::Source {
        return None;
    }
    let art = app.math_art.get(&block)?;
    let chosen = if form == crate::app::MathForm::Display {
        &art.display
    } else {
        &art.inline
    };
    let x = area.x + node.indent.min(area.width.saturating_sub(1));
    let w = usize::from(avail);
    for line in chosen
        .rows
        .iter()
        .skip(usize::try_from(skip).unwrap_or(usize::MAX))
    {
        if y >= area.bottom() {
            break;
        }
        frame
            .buffer_mut()
            .set_stringn(x, y, line, w, crate::theme::marker());
        y += 1;
    }
    let len = u32::try_from(chosen.rows.len()).unwrap_or(u32::MAX);
    let trailing = app.layout.height(block).saturating_sub(len.max(skip));
    Some(
        y.saturating_add(u16::try_from(trailing).unwrap_or(u16::MAX))
            .min(area.bottom()),
    )
}

/// Where a block's own column starts, and how wide it is, inside the full
/// text area.
///
/// Prose sits in the fixed measure column so consecutive paragraphs line up.
/// A block with an intrinsic width of its own may be wider than that; a table
/// centres on the page axis by its aligned width, and anything else keeps the
/// prose column's left edge and simply extends right. Code is deliberately in
/// the second group: centring it by its longest line would make consecutive
/// blocks jitter horizontally, which reads worse than the asymmetry.
fn block_area(app: &App, block: BlockIdx, full: Rect) -> Rect {
    // Geometry comes from `App` so paint and hit-testing cannot disagree —
    // they did, for every kind that bleeds past the measure. See
    // `App::block_span_x`.
    let (x, w) = app.block_span_x(block);
    Rect::new(x, full.y, w, full.height)
}

/// Why a mermaid block is still source, when a limit is why
/// ([`App::diagram_refused`]): a dim line on the block's own gap row, left
/// of the copy chip — the row the layout guarantees and nothing else
/// paints, so it costs no rows and covers no text. Without it a diagram
/// refused for its size looks exactly like one with a typo in it, and `r`
/// over it looks like a key that does nothing.
///
/// Not while the reader has turned the drawings off: every diagram is text
/// then, by choice.
fn paint_refusal(frame: &mut Frame, app: &App, block: BlockIdx, area: Rect, skip: u32, y: u16) {
    if !app.show_rendered {
        return;
    }
    let Some(why) = app.diagram_refused.get(&block) else {
        return;
    };
    let rows_here = app
        .layout
        .content_height(&app.doc, block)
        .saturating_sub(skip);
    let gap_y = y.saturating_add(u16::try_from(rows_here).unwrap_or(u16::MAX));
    let x = area.x + app.doc.node_for_block(block).indent.min(area.width);
    // Up to a cell short of the chip (`[copy]` at its widest).
    let room = area.right().saturating_sub(x).saturating_sub(7);
    if gap_y >= area.y && gap_y < area.bottom() && room > 0 {
        frame
            .buffer_mut()
            .set_stringn(x, gap_y, why.caption(), usize::from(room), theme::dim());
    }
}

/// A block's margin marks, a refused diagram's caption, and a code block's
/// copy chip.
///
/// Decoration, never in the text — the standing rule the fold `▸` and the
/// table `│` separators both follow.
fn paint_block_cursor(
    frame: &mut Frame,
    app: &App,
    block: BlockIdx,
    area: Rect,
    skip: u32,
    y: u16,
    targets: &mut Targets,
) {
    paint_margin_marks(frame, app, block, area, skip, y, targets);
    paint_refusal(frame, app, block, area, skip, y);
    if app.code_focus != Some(block) {
        // Every code block says it can be copied, not only the one the
        // block cursor is on: `y` is a key, and a reader who does not know
        // it had no way to find this. A dim word on the block's own gap row
        // — which the layout guarantees and nothing else paints — so it
        // covers no text and costs no rows; hovering lights it.
        if matches!(
            app.doc.node_for_block(block).kind,
            NodeKind::CodeBlock { .. }
        ) {
            let rows_here = app
                .layout
                .content_height(&app.doc, block)
                .saturating_sub(skip);
            let gap_y = y.saturating_add(u16::try_from(rows_here).unwrap_or(u16::MAX));
            let label = "copy";
            let chip_w = u16::try_from(label.len()).unwrap_or(u16::MAX);
            let from = area.right().saturating_sub(chip_w);
            if gap_y >= area.y && gap_y < area.bottom() && from > area.x {
                frame
                    .buffer_mut()
                    .set_stringn(from, gap_y, label, label.len(), theme::dim());
                targets.push(
                    Action::YankBlockAt(block),
                    Zone::new(from, gap_y, chip_w, 1),
                    Z_CHROME,
                );
            }
        }
        return;
    }
    let rows_here = app
        .layout
        .content_height(&app.doc, block)
        .saturating_sub(skip);
    // The copy chip: one button on the block's trailing gap row, which the
    // layout guarantees and nothing paints — decoration never covers text.
    // Same action as `y`, for the hand already on the pointer.
    let gap_y = y.saturating_add(u16::try_from(rows_here).unwrap_or(u16::MAX));
    if gap_y >= area.y && gap_y < area.bottom() {
        let label = "[copy]";
        let chip_w = u16::try_from(label.len()).unwrap_or(u16::MAX);
        let right = area.right();
        let from = right.saturating_sub(chip_w);
        if from > area.x {
            frame
                .buffer_mut()
                .set_stringn(from, gap_y, label, label.len(), theme::button());
            targets.push(
                Action::YankBlock,
                Zone::new(from, gap_y, chip_w, 1),
                Z_CHROME,
            );
        }
    }
}

/// The fold marker a block's first row wears, and the byte a click on it
/// folds: `▸` on a folded heading, `▸`/`▾` on a `<details>` summary.
fn fold_mark(app: &App, block: BlockIdx) -> Option<(&'static str, u32)> {
    let node = app.doc.node_for_block(block);
    // One summary per block is the shape that exists.
    if let Some((i, region)) = app
        .doc
        .details
        .iter()
        .enumerate()
        .find(|(_, r)| node.doc.contains(&r.summary.start))
    {
        let folded = app.folded_details.contains(&(i as u32));
        return Some((if folded { "▸" } else { "▾" }, region.summary.start));
    }
    (matches!(node.kind, NodeKind::Heading { .. }) && app.folded.contains(&node.id))
        .then_some(("▸", node.doc.start))
}

/// The marks in the margin left of a block, laid out together so that none
/// of them costs another.
///
/// Four marks compete for at most two cells per row: the **state column**
/// next to the text (`x - 1`) and the **fold column** beyond it (`x - 2`).
///
/// - A **bar** runs down the state column on every content row: the change
///   bar `▎` (the last reload touched this block) or the code cursor `┃`.
/// - A **point mark** sits on the first row: the bookmark dot `▪` in the
///   state column, and the fold marker in the fold column.
/// - Where a point mark and a bar need the same cell, the mark is cut into
///   the bar ([`theme::bar_cut`]): the glyph says which mark, the reversed
///   cell says the bar runs through it. The code cursor on a changed block
///   is its `┃` cut the same way. Nothing is painted over anything else.
/// - In a one-cell margin there is no fold column, so the fold marker moves
///   into the state column — unless a bookmark needs that cell. The bookmark
///   wins it because nothing else says a block is bookmarked, while the fold
///   state still shows as the trailing `…` (or as the open body below a
///   summary), and a click on the heading row folds just as the marker does.
/// - With no margin at all nothing is painted: the fold marker used to land
///   on the heading's first letter, and its target over the text.
///
/// A fold target is registered exactly where a fold marker is painted.
fn paint_margin_marks(
    frame: &mut Frame,
    app: &App,
    block: BlockIdx,
    area: Rect,
    skip: u32,
    y: u16,
    targets: &mut Targets,
) {
    let m = area.x;
    if m == 0 || y >= area.bottom() {
        return;
    }
    let state_x = m - 1;
    let node = app.doc.node_for_block(block);
    let first = skip == 0;
    let changed = app.changed.binary_search(&block).is_ok();
    let focused = app.code_focus == Some(block);
    let bookmarked = first && app.marks.contains(&node.doc.start);
    let fold = if first { fold_mark(app, block) } else { None };
    // The bar this block's state column carries, and its style.
    let bar = match (focused, changed) {
        (true, true) => Some(("┃", theme::bar_cut(theme::lamp()))),
        (true, false) => Some(("┃", theme::marker())),
        (false, true) => Some(("▎", theme::lamp())),
        (false, false) => None,
    };
    // The style a point mark takes when it lands on the bar's cell: cut into
    // the change bar's colour when there is a change, else the cursor's.
    let cut = |own: Style| match (changed, focused) {
        (true, _) => theme::bar_cut(theme::lamp()),
        (false, true) => theme::bar_cut(theme::marker()),
        (false, false) => own,
    };
    // `content_height`, not `height`: the trailing gap belongs to the block
    // but is not part of it, and a bar running into the spacing row reads as
    // if the block were three lines long when it is one.
    let rows_here = app
        .layout
        .content_height(&app.doc, block)
        .saturating_sub(skip);
    let buf = frame.buffer_mut();
    if let Some((glyph, style)) = bar {
        for r in 0..u16::try_from(rows_here).unwrap_or(u16::MAX) {
            let yy = y.saturating_add(r);
            if yy >= area.bottom() {
                break;
            }
            buf.set_stringn(state_x, yy, glyph, 1, style);
        }
    }
    // The fold marker's cell: its own column when there is one.
    let fold_x = match fold {
        Some(_) if m >= 2 => Some(m - 2),
        Some(_) if !bookmarked => Some(state_x),
        _ => None,
    };
    if bookmarked {
        buf.set_stringn(state_x, y, "▪", 1, cut(theme::lamp()));
    }
    if let (Some((glyph, at)), Some(fx)) = (fold, fold_x) {
        let style = if fx == state_x {
            cut(theme::dim())
        } else {
            theme::dim()
        };
        buf.set_stringn(fx, y, glyph, 1, style);
        // A folded heading's marker is the only way back into the section
        // that LOOKS like one: the words it hides are not painted. (A click
        // on the heading row folds too — the two must agree.)
        targets.push(Action::FoldAt(at), Zone::new(fx, y, 1, 1), Z_CHROME);
    }
}

/// The section tree in the left margin: every heading, indented by level,
/// with the enclosing ones lit. Only when [`App::gutter_w`] reserved the
/// columns — paint must ask the same function the layout width came from,
/// or the text would be wrapped for one geometry and drawn in another.
fn paint_margin_outline(frame: &mut Frame, app: &App, area: Rect) {
    let g = app.gutter_w();
    if g == 0 {
        return;
    }
    let rows = app.margin_rows();
    let h = usize::from(area.height);
    let first = crate::app::margin_first(&rows, h);
    let buf = frame.buffer_mut();
    for (i, (b, level, here)) in rows.iter().skip(first).take(h).enumerate() {
        let Ok(off) = u16::try_from(i) else { break };
        let y = area.y + off;
        if y >= area.bottom() {
            break;
        }
        let node = app.doc.node_for_block(*b);
        let label = &app.doc.text[node.doc.start as usize..node.doc.end as usize];
        let indent = usize::from(level.saturating_sub(1)).min(3);
        let style = if *here {
            theme::selected()
        } else {
            theme::dim()
        };
        if *here {
            buf.set_stringn(crate::app::PAD_LEFT, y, "▸", 1, theme::lamp());
        }
        // Cut with an ellipsis, never silently mid-word: the status row's
        // own rule (`status::shorten`). Clipped by the cell budget alone,
        // "Reading what an agent just wrote" read "Reading what an ag".
        let room = g.saturating_sub(2);
        let pad = "  ".repeat(indent);
        let text = format!(
            "{pad}{}",
            crate::status::shorten(label, room.saturating_sub(display_width(&pad)))
        );
        buf.set_stringn(crate::app::PAD_LEFT + 1, y, &text, usize::from(room), style);
    }
}
/// An empty document, said out loud.
///
/// It used to paint a blank body under a status row reading `100%`, which
/// is indistinguishable from a reader that failed to load something.
/// Returns whether it handled the frame.
fn paint_if_empty(frame: &mut Frame, app: &App, full: Rect) -> bool {
    if !app.doc.text.is_empty() {
        return false;
    }
    frame.buffer_mut().set_stringn(
        full.x,
        full.y,
        if app.is_live_pipe() {
            "Waiting for text…"
        } else if app.showing_pipe() {
            "This input is empty."
        } else {
            "This file is empty."
        },
        full.width as usize,
        theme::dim(),
    );
    true
}

#[allow(clippy::too_many_lines)] // one branch per painted block kind
fn paint_rows(
    frame: &mut Frame,
    app: &App,
    full: Rect,
    painted: &mut Painted,
    images: &mut HashMap<BlockIdx, StatefulProtocol>,
) {
    if paint_if_empty(frame, app, full) {
        return;
    }
    // One buffer for the whole frame: after the first block this allocates
    // nothing. There is no row cache — see layout.rs.
    let mut rows: Vec<Row> = Vec::new();
    let mut y = full.y;
    let mut block = app.layout.block_at_row(app.view.scroll_row);
    let mut skip = app
        .view
        .scroll_row
        .saturating_sub(app.layout.row_start(block));

    while y < full.bottom() && block.get() < app.doc.block_count() {
        // A folded-away block owns zero rows; it is not on the page. The
        // layout already excluded it from every row computation — paint
        // must walk past it or it would draw rows the layout never counted.
        if app.layout.height(block) == 0 {
            block = BlockIdx(block.0 + 1);
            continue;
        }
        // Each block paints into ITS OWN column — prose in the measure, a
        // wide table across the page. Shadowing `area` here means every
        // painter below sees the block's geometry and none of them has to
        // know the measure exists.
        let area = block_area(app, block, full);
        paint_block_cursor(frame, app, block, area, skip, y, &mut painted.targets);
        // A rendered mermaid diagram paints its art lines instead of the
        // block's wrapped source — properly line-skipped on partial scroll,
        // which text can do and pixels cannot. Wider-than-viewport art
        // right-clips like a wide code line.
        if app.show_rendered
            && let Some(art) = app.diagram_art.get(&block)
        {
            let node = app.doc.node_for_block(block);
            let x = area.x + node.indent.min(area.width.saturating_sub(1));
            let w = usize::from(area.width.saturating_sub(node.indent));
            let total = app.layout.height(block);
            for line in art.iter().skip(usize::try_from(skip).unwrap_or(usize::MAX)) {
                if y >= area.bottom() {
                    break;
                }
                frame
                    .buffer_mut()
                    .set_stringn(x, y, line, w, crate::theme::marker());
                y += 1;
            }
            // Consume the block's remaining layout rows (spacing included):
            // the art loop already consumed `art_len - skip` visible lines.
            let art_len = u32::try_from(art.len()).unwrap_or(u32::MAX);
            let trailing = total.saturating_sub(art_len.max(skip));
            y = y
                .saturating_add(u16::try_from(trailing).unwrap_or(u16::MAX))
                .min(area.bottom());
            skip = 0;
            block = BlockIdx(block.0 + 1);
            continue;
        }

        // Rendered math paints its art lines, line-skipped on partial scroll
        // exactly like a diagram. Which form is chosen is `App::math_form`'s
        // call, and paint MUST ask it rather than deciding independently, or
        // height and paint disagree about how many rows this block occupies.
        if let Some(next_y) = paint_math(frame, app, area, block, skip, y) {
            y = next_y;
            skip = 0;
            block = BlockIdx(block.0 + 1);
            continue;
        }

        // A ready image paints once, as a widget into the visible slice of
        // its block — not row by row. Partially scrolled blocks render a
        // top-anchored crop into the intersection: the documented v1
        // limitation, and still better than glyphs.
        if let Some(proto) = images.get_mut(&block) {
            let node = app.doc.node_for_block(block);
            let total = app.layout.height(block);
            let content = app.layout.content_height(&app.doc, block);
            let remaining = u32::from(area.bottom().saturating_sub(y));
            // The widget gets only the CONTENT rows — the trailing spacing row
            // stays blank, or the picture stretches into the gap.
            let content_visible = content.saturating_sub(skip).min(remaining);
            if content_visible > 0 {
                let x = area.x + node.indent.min(area.width.saturating_sub(1));
                let w = area.width.saturating_sub(node.indent);
                let rect = Rect::new(x, y, w, u16::try_from(content_visible).unwrap_or(u16::MAX));
                frame.render_stateful_widget(StatefulImage::new(), rect, proto);
                painted.targets.push(
                    Action::ImageOpen(Some(block)),
                    Zone::new(rect.x, rect.y, rect.width, rect.height),
                    Z_DOC,
                );
            }
            let consumed = total.saturating_sub(skip).min(remaining);
            y += u16::try_from(consumed).unwrap_or(u16::MAX);
            skip = 0;
            block = BlockIdx(block.0 + 1);
            continue;
        }

        // Only the rows this frame can show: a huge paragraph is wrapped a
        // chunk at a time, never whole (see `Layout::rows_window`).
        let want = u32::from(area.bottom().saturating_sub(y));
        let base = app
            .layout
            .rows_window(&app.doc, block, skip, want, &mut rows);
        let first_y = y;
        // The block's last CONTENT row: `rows` ends in the spacing row(s).
        let last = usize::try_from(app.layout.content_height(&app.doc, block))
            .unwrap_or(usize::MAX)
            .saturating_sub(1);
        for (i, row) in rows
            .iter()
            .enumerate()
            .map(|(i, row)| (i + base as usize, row))
            .skip((skip - base) as usize)
        {
            if y >= area.bottom() {
                break;
            }
            paint_row(frame, app, block, row, i == last, area, y, painted);
            y += 1;
        }
        if matches!(app.doc.node_for_block(block).kind, NodeKind::Image { .. }) && y > first_y {
            // Any image's alt text opens the lightbox. A refused one says it
            // can be shown — but the press only ASKS: the alt text is the
            // document's to choose and can read as prose, and a target fires
            // on the press, so a press meant to start a selection consented
            // before any file name was on screen (cold review, 2026-11-14).
            // The lightbox names the path; only its answer consents.
            if app.image_outside.contains_key(&block) {
                paint_show_outside(frame, app, block, area, (first_y, skip, y));
            }
            painted.targets.push(
                Action::ImageOpen(Some(block)),
                Zone::new(area.x, first_y, area.width, y - first_y),
                Z_DOC,
            );
        }
        // A folded heading wears its state: a gutter marker and a trailing
        // ellipsis. Decoration only — neither is in the text, so search and
        // selection never see them. A `<details>` summary wears the same.
        if y > first_y {
            paint_fold_ellipsis(frame, app, block, area, (first_y, skip, y));
        }
        // Spotlight (`S`): a block that does not hold the viewport's centre
        // row falls into shadow. Applied AFTER the block paints, over every
        // cell it touched, so text and decoration dim together. Kitty-protocol
        // pixels cannot take a cell modifier and stay bright — accepted.
        if app.focus {
            let center = full.y + full.height / 2;
            if !(first_y..y).contains(&center) {
                let buf = frame.buffer_mut();
                // Never past the frame, whatever a block says its span is.
                let (right, bottom) =
                    (area.right().min(buf.area.right()), y.min(buf.area.bottom()));
                for yy in first_y..bottom {
                    for xx in area.x..right {
                        let cell = &mut buf[(xx, yy)];
                        let st = cell.style();
                        cell.set_style(st.add_modifier(Modifier::DIM));
                    }
                }
            }
        }
        skip = 0;
        block = BlockIdx(block.0 + 1);
    }
}

/// The trailing `…` on a folded heading or `<details>` summary. Its margin
/// marker is [`paint_margin_marks`]'s. Decoration only — none of it is in
/// the text, so search and selection never see any of it.
///
/// It goes after the LAST row the text wraps onto. It used to be placed one
/// cell past the whole text's width on the block's FIRST row, so a heading
/// that wrapped put it off the right edge, and it was simply not drawn.
/// `skip` rows of the block are scrolled off above `first_y`; `bottom` is
/// the row below the last one painted.
fn paint_fold_ellipsis(
    frame: &mut Frame,
    app: &App,
    block: BlockIdx,
    area: Rect,
    (first_y, skip, bottom): (u16, u32, u16),
) {
    let node = app.doc.node_for_block(block);
    let mut ends = Vec::new();
    if matches!(node.kind, NodeKind::Heading { .. }) && app.folded.contains(&node.id) {
        ends.push(node.doc.end);
    }
    for (i, region) in app.doc.details.iter().enumerate() {
        if !node.doc.contains(&region.summary.start) {
            continue;
        }
        if app.folded_details.contains(&(i as u32)) {
            // The ellipsis trails the summary text itself, which may sit
            // after other stripped text in the same block.
            ends.push(region.summary.end);
        }
        break; // one summary per block is the shape that exists
    }
    if ends.is_empty() {
        return;
    }
    let mut rows = Vec::new();
    app.layout.rows_for(&app.doc, block, &mut rows);
    let buf = frame.buffer_mut();
    for end in ends {
        let Some((i, r)) = rows
            .iter()
            .enumerate()
            .rfind(|(_, r)| r.doc.start < end && end <= r.doc.end)
        else {
            continue;
        };
        let Some(y) = u32::try_from(i)
            .ok()
            .and_then(|i| i.checked_sub(skip))
            .and_then(|i| u16::try_from(i).ok())
            .map(|i| first_y.saturating_add(i))
            .filter(|&y| y < bottom)
        else {
            continue;
        };
        let text = &app.doc.text[r.doc.start as usize..end as usize];
        let after = area
            .x
            .saturating_add(r.indent)
            .saturating_add(carrel_core::display_width(text))
            .saturating_add(1);
        if after < area.right() {
            buf.set_stringn(after, y, "…", 1, theme::dim());
        }
    }
}

/// The `[outside this folder — click to show]` chip after a refused image's
/// alt text, on the block's last content row; the short form where the long
/// one will not fit, nothing where neither will (the block still opens the
/// lightbox, and the status note says so). The click it invites opens the
/// lightbox, which names the path and asks; it never consents itself. Decoration only, like the fold
/// ellipsis: the alt text is the display text, and nothing is added to it.
fn paint_show_outside(
    frame: &mut Frame,
    app: &App,
    block: BlockIdx,
    area: Rect,
    (first_y, skip, bottom): (u16, u32, u16),
) {
    let mut rows = Vec::new();
    app.layout.rows_for(&app.doc, block, &mut rows);
    let last = app.layout.content_height(&app.doc, block).saturating_sub(1);
    let Some(r) = rows.get(last as usize) else {
        return;
    };
    let Some(y) = last
        .checked_sub(skip)
        .and_then(|i| u16::try_from(i).ok())
        .map(|i| first_y.saturating_add(i))
        .filter(|&y| y < bottom)
    else {
        return;
    };
    let text = &app.doc.text[r.doc.start as usize..r.doc.end as usize];
    let after = area
        .x
        .saturating_add(r.indent)
        .saturating_add(carrel_core::display_width(text.trim_end()))
        .saturating_add(1);
    let room = area.right().saturating_sub(after);
    let Some(label) = [
        crate::images::SHOW_OUTSIDE,
        crate::images::SHOW_OUTSIDE_SHORT,
    ]
    .into_iter()
    .find(|l| carrel_core::display_width(l) <= room) else {
        return;
    };
    frame
        .buffer_mut()
        .set_stringn(after, y, label, usize::from(room), theme::button());
}

#[allow(clippy::too_many_lines)]
/// `last` says this is the block's final row — a fact of the row stream, not
/// of the row, which only the caller holding the stream knows.
#[allow(clippy::too_many_arguments)]
fn paint_row(
    frame: &mut Frame,
    app: &App,
    block: BlockIdx,
    row: &Row,
    last: bool,
    area: Rect,
    y: u16,
    painted: &mut Painted,
) {
    let Painted { links, targets, .. } = painted;
    let node = app.doc.node_for_block(block);
    let original_indent = row.indent;
    let clipped = app.visible_row(row);
    let row = &clipped;

    // Card mode: an overflowing table lays out as label/value cards instead
    // of keeping full rows, unless `t` has switched to horizontally
    // scrollable columns. Recomputed at paint, never stored — the same rule `Layout`
    // used to decide the row stream in the first place.
    let cards = matches!(node.kind, NodeKind::Table { .. })
        && !app.layout.wrap_tables()
        && crate::layout::table_overflows(node, app.layout.width());

    let base = match &node.kind {
        NodeKind::Heading { level } => theme::heading(*level),
        // An alert's label line: the kind's colour, bold.
        NodeKind::AlertLabel { kind } => theme::alert(*kind).add_modifier(Modifier::BOLD),
        // An image rendering as alt text: loading, failed, or remote.
        NodeKind::Image { .. } => theme::dim(),
        // Frontmatter: values in the card's muted ink; keys are styled over
        // it after the text paints (stage 3d).
        NodeKind::Metadata { .. } => theme::meta_value(),
        // A table's header is its first logical line.
        NodeKind::Table { .. } => {
            let text = app.doc.block_text(block);
            let first_nl = text
                .find('\n')
                .map_or(node.doc.end, |i| node.doc.start + i as u32);
            if row.doc.end <= first_nl {
                Style::default().add_modifier(ratatui::style::Modifier::BOLD)
            } else {
                Style::default()
            }
        }
        _ => Style::default(),
    };

    {
        let buf = frame.buffer_mut();

        // 1. Quote bars — EVERY row. A prefix is first-row-only; a quote bar is
        //    not, or a wrapped blockquote loses its bar partway down. Inside
        //    a GFM alert the bars take the kind's colour.
        let bar = match node.alert {
            Some(kind) => theme::alert(kind),
            None => theme::quote_bar(),
        };
        // Nesting too deep for the column is drawn in from the left
        // (`layout::nest_shift`, already taken off the rows): the bars that
        // would fall off the left edge are not drawn, and a dim `«` in the
        // first cell says levels are hidden there.
        let shift = crate::layout::nest_shift(node.indent, app.layout.block_width(&node.kind));
        for &col in &node.quote_cols {
            let Some(col) = col.checked_sub(shift) else {
                continue;
            };
            let x = area.x + col;
            if x < area.right() {
                buf.set_stringn(x, y, "│ ", 2, bar);
            }
        }
        if shift > 0 && !matches!(row.kind, RowKind::Decoration) {
            buf.set_stringn(area.x, y, "«", 1, theme::dim());
        }

        // 1a. Decoration rows carry no text: a card rule, an image
        //     placeholder, or a block's trailing gap. Only a card rule
        //     (anchored away from the block's own start — Task 3's
        //     discriminator) or the first gap row below a scrollable table
        //     paints anything; the latter carries its pan controls.
        if let RowKind::Decoration = row.kind {
            if app.wrap_tables
                && app.table_max_offset(block) > 0
                && row.doc.start == node.doc.start
                && app.view.scroll_row + u32::from(y - app.text_y())
                    == app.layout.row_start(block) + app.layout.content_height(&app.doc, block)
            {
                let offset = app.table_offset(block);
                let max = app.table_max_offset(block);
                let mut x = area.x + node.indent;
                for (label, delta, enabled) in [("[←]", -1, offset > 0), ("[→]", 1, offset < max)]
                {
                    if x + 3 <= area.right() {
                        buf.set_stringn(
                            x,
                            y,
                            label,
                            3,
                            if enabled {
                                theme::marker()
                            } else {
                                theme::dim()
                            },
                        );
                        if enabled {
                            targets.push(
                                Action::TableScroll {
                                    block: Some(block),
                                    delta,
                                },
                                Zone::new(x, y, 3, 1),
                                Z_DOC,
                            );
                        }
                    }
                    x = x.saturating_add(4);
                }
                if x < area.right() {
                    buf.set_stringn(
                        x,
                        y,
                        format!(
                            "table {}–{}",
                            offset + 1,
                            offset + u32::from(area.width.saturating_sub(node.indent))
                        ),
                        usize::from(area.right() - x),
                        theme::dim(),
                    );
                }
            }
            if cards {
                paint_card_rule(buf, node, row, area, y, node.indent, app.layout.width());
            }
            return;
        }

        // 2. Prefix — first row only, painted INTO the reserved inset so
        //    continuation rows hang under the text rather than under the bullet.
        if let (
            RowKind::Text {
                first_in_block: true,
                ..
            },
            Some(p),
        ) = (row.kind, node.prefix.as_ref())
        {
            let x = area.x + row.indent.saturating_sub(p.width);
            if x < area.right() {
                buf.set_stringn(x, y, &*p.text, p.width as usize, theme::marker());
            }
        }

        // 2b. The continuation marker. Punctuation, not content — and only for
        //     code, where losing the indentation context actively misleads.
        //     The core reserved CONTINUATION_COLS in row.indent for exactly this.
        if let RowKind::Text {
            continued: true, ..
        } = row.kind
            && matches!(node.kind, NodeKind::CodeBlock { .. })
        {
            let x = area.x + row.indent.saturating_sub(carrel_core::CONTINUATION_COLS);
            if x < area.right() {
                buf.set_stringn(x, y, "↳ ", 2, theme::dim());
            }
        }

        // 2c. Card gutter label — body value rows only.
        if cards {
            paint_card_label(buf, app, node, row, area, y, node.indent);
        }

        // 3. Text — shared with the footnote peek, which paints the same
        //    rows into its own box.
        let x = paint_text(buf, app, block, row, area, y, base);
        paint_cut_mark(buf, row, x, area, y);
    }

    // 3d. The frontmatter card. Its rows are ordinary rows — the value column
    //     was aligned at parse and wrapped values hang under it in the core —
    //     so what is painted here is only what is not in the text: the rule
    //     in the gutter `indent` reserved, the key's weight, and the tags'
    //     buttons, each placed through `cols_for_doc_range` on THIS row.
    if let NodeKind::Metadata { .. } = node.kind {
        paint_card_row(frame, app, node, row, last, area, y, targets);
    }

    // 3a. Table column separators: a dim │ in the middle of each 2-cell gap,
    //     painted over synthetic padding. Only on unwrapped rows — a wrapped
    //     table row's columns no longer line up, and its continuation carries
    //     none of the cumulative offsets. In card mode the columns are no
    //     longer aligned on body rows at all (one column per row, under the
    //     gutter), so this pass runs only on the legend — with a `·` instead
    //     of a `│`, since there is no cell content on either side of it.
    //     The legend wraps like prose, so a card separator is found by BYTE:
    //     the middle of the three synthetic spaces before each header cell,
    //     painted only on the row that holds both that gap and the cell
    //     after it. Counting columns from the line start, as the column view
    //     does, is only right on the first row — the bug that left every
    //     wrapped legend row without its separators.
    if let NodeKind::Table { cols, cell_starts } = &node.kind
        && let RowKind::Text { continued, .. } = row.kind
    {
        let ncols = cols.len();
        let header_end = cell_starts.get(ncols).copied().unwrap_or(node.doc.end);
        // Same shape as stage 2c's body-row test, so the two boundary checks
        // cannot drift apart: a row is body once it starts at or past the
        // first body cell.
        let is_body = row.doc.start >= header_end;
        if cards && !is_body {
            paint_legend_seps(frame.buffer_mut(), app, node, row, area, y);
        } else if !cards && !continued {
            paint_column_seps(
                frame.buffer_mut(),
                app,
                cols,
                row,
                (area, y),
                area.x.saturating_add(original_indent),
                app.table_offset(block),
                !app.wrap_tables,
            );
        }
    }

    // 3b. Links on this row: collect spans for the OSC 8 pass, and repaint
    //     the one `Tab` selected. The selected link keeps its highlight
    //     as well as its OSC wrapper.
    {
        let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
        for inline in node.inlines.iter().filter(|i| i.link.is_some()) {
            if inline.doc.end <= row.doc.start || inline.doc.start >= row.doc.end {
                continue;
            }
            let clamped = inline.doc.start.max(row.doc.start)..inline.doc.end.min(row.doc.end);
            let (c0, c1) = cols_for_doc_range(row_text, row.doc.start, row.indent, &clamped);
            if c1 <= c0 {
                continue;
            }
            let x0 = area.x + c0;
            let w = (c1 - c0).min(area.right().saturating_sub(x0));
            if w == 0 {
                continue;
            }
            // Clickable wherever it is painted, and pushed before the two
            // style branches below so the link `Tab` has already selected is
            // no less clickable than the rest.
            if let Some(id) = inline.link {
                targets.push(Action::LinkOpen(id.0), Zone::new(x0, y, w, 1), Z_DOC);
            }
            // The link `Tab` is on wears its highlight, and is a hyperlink
            // like the rest: the pass repaints a span in the style its
            // cells have (`settle_links`), so the highlight survives it.
            if inline.link == app.selected_link {
                frame
                    .buffer_mut()
                    .set_style(Rect::new(x0, y, w, 1), theme::link_selected());
            }
            if let Some(id) = inline.link.filter(|id| !app.dead_links.contains(id)) {
                // (A dead link gets no hyperlink wrapper: handing the
                // terminal a `file://` that is not there is the same dead
                // end, moved somewhere carrel cannot explain it.)
                // A wikilink's stored target is a note name, not a URI: OSC 8
                // gets a file:// URI when the open-time resolution found the
                // note, and nothing at all when it didn't — a terminal cannot
                // click a name.
                let url = if app.doc.is_wikilink(id) {
                    match app.wiki.get(&id) {
                        Some(p) => crate::ansi::osc8_local(p, &app.doc.links[id.0 as usize]),
                        None => continue,
                    }
                } else {
                    // An address goes as written — nothing a hostile one
                    // holds can reach the terminal as anything but
                    // printable ASCII. A file beside the document goes as
                    // the file it was found to be when the document
                    // arrived. Anything else — `#heading`, a path outside
                    // the folder, one past the number looked up — is not
                    // something a terminal can open, so it is not sent.
                    let dest = &app.doc.links[id.0 as usize];
                    if crate::app::has_scheme(dest) {
                        crate::ansi::osc8_target(dest)
                    } else if let Some(file) = app.link_files.get(&id) {
                        crate::ansi::osc8_local(file, dest)
                    } else {
                        continue;
                    }
                };
                // Skip absurd URLs outright — the OSC pass re-emits every
                // frame, and terminals cap near 2 KiB anyway.
                if url.is_empty() || url.len() > crate::links::MAX_URL {
                    continue;
                }
                links.push(OscLink {
                    x: x0,
                    y,
                    w,
                    // Both read back by `settle_links`, after hover and the
                    // overlays: the text is whatever the cells end up
                    // holding, never a second copy of the document's.
                    text: String::new(),
                    url,
                    style: Style::default(),
                });
            }
        }
    }

    // 3c. Footnote marks on this row are buttons: a click shows the
    //     footnote's text in place.
    push_footnote_marks(app, row, area, y, targets, Z_DOC);

    // 3c'. Inline `#tags` are buttons: the tags page, open at that tag — the
    //      same as a tag on the frontmatter card. The core found them once
    //      at parse; this is a bisection, not a scan. Painted in the link
    //      ink so a reader sees there is something to click.
    {
        let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
        for tag in app.doc.tags_in(row.doc.clone()) {
            let clamped = tag.start.max(row.doc.start)..tag.end.min(row.doc.end);
            let (c0, c1) = cols_for_doc_range(row_text, row.doc.start, row.indent, &clamped);
            let x0 = area.x + c0;
            let w = c1.saturating_sub(c0).min(area.right().saturating_sub(x0));
            if w > 0 {
                let rect = Rect::new(x0, y, w, 1);
                frame.buffer_mut().set_style(rect, theme::tag());
                targets.push(Action::TagOpen(tag.start), Zone::new(x0, y, w, 1), Z_DOC);
            }
        }
    }

    // Saved highlights sit below selection and search styles, in doc space.
    for (index, entry) in app.notes.entries.iter().enumerate() {
        if let Some(range) = &entry.range {
            let clamped = range.start.max(row.doc.start)..range.end.min(row.doc.end);
            if clamped.start < clamped.end {
                let text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
                let (left, right) = cols_for_doc_range(text, row.doc.start, row.indent, &clamped);
                let x = area.x.saturating_add(left);
                let width = right
                    .saturating_sub(left)
                    .min(area.right().saturating_sub(x));
                if width > 0 {
                    frame.buffer_mut().set_style(
                        Rect::new(x, y, width, 1),
                        if app.notes.current == Some(index) {
                            theme::annotation_current()
                        } else {
                            theme::annotation()
                        },
                    );
                }
            }
        }
    }

    // 3.5. The mouse selection — same style-repaint mechanism as search
    // highlights, painted before them so the current match stays visible
    // inside a selection.
    if let Some(sel) = &app.selection {
        let clamped = sel.start.max(row.doc.start)..sel.end.min(row.doc.end);
        if clamped.start < clamped.end {
            let text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
            let (c0, c1) = cols_for_doc_range(text, row.doc.start, row.indent, &clamped);
            if c1 > c0 {
                let x0 = area.x + c0;
                let w = (c1 - c0).min(area.right().saturating_sub(x0));
                if w > 0 {
                    frame
                        .buffer_mut()
                        .set_style(Rect::new(x0, y, w, 1), theme::selection());
                }
            }
        }
    }

    // 4. Highlights LAST — repaint style over cell rects. Never split spans.
    paint_matches(frame.buffer_mut(), app, row, area, y);
}

/// Stage 3 of a row: its text, from `Document::text`, in its style runs —
/// syntax tokens for code, inline runs for everything else. Returns the
/// column after the last cell painted. `area.x + row.indent` is where the
/// text starts and nothing is painted at or past `area.right()`.
#[allow(clippy::too_many_arguments)]
fn paint_text(
    buf: &mut Buffer,
    app: &App,
    block: BlockIdx,
    row: &Row,
    area: Rect,
    y: u16,
    base: Style,
) -> u16 {
    let node = app.doc.node_for_block(block);
    // 3. Text. Code blocks split by semantic syntax tokens; everything
    //    else splits by inline style runs. The two never coexist on one
    //    node — code blocks have empty `inlines`, prose has empty `tokens`.
    let code_block = matches!(node.kind, NodeKind::CodeBlock { .. });
    let code_base = theme::token(carrel_core::TokenKind::Plain);
    // Lazy: the first paint of a code block computes its tokens.
    let tokens = if code_block {
        app.doc.tokens(block)
    } else {
        &[]
    };
    let mut x = area.x + row.indent;
    let mut at = row.doc.start;
    while at < row.doc.end && x < area.right() {
        let (style, end) = if code_block {
            run_at(tokens, at, row.doc.end, code_base, |t| theme::token(t.kind))
        } else {
            run_at(&node.inlines, at, row.doc.end, base, |i| {
                let style = base.patch(theme::inline(i.style));
                // A link that leads nowhere says so before it is clicked.
                if i.link.is_some_and(|id| app.dead_links.contains(&id)) {
                    style.patch(theme::dead_link())
                } else {
                    style
                }
            })
        };
        let s = &app.doc.text[at as usize..end as usize];
        // Table cells are separated by a synthetic '\t' — a cell boundary
        // in the text, not a tab to expand. `set_stringn` SKIPS control
        // characters, so leaving it would butt two cells together
        // ("resizeNo shipping"); a space is what it paints as. The `│`
        // rules are decoration drawn elsewhere, and the card view finds
        // cells through `NodeKind::Table::cell_starts`, not through this.
        let s: &str = &if s.contains('\t') {
            Cow::Owned(s.replace('\t', " "))
        } else {
            Cow::Borrowed(s)
        };
        let (nx, _) = buf.set_stringn(x, y, s, (area.right() - x) as usize, style);
        x = nx;
        at = end;
    }

    x
}

/// Stage 3c of a row: each footnote mark on it is a button that shows the
/// footnote in place. Found once per document, so this is a bisection and
/// not a scan. `z` is the layer the row is painted on — the document's, or
/// the peek box's for a mark inside a footnote.
fn push_footnote_marks(app: &App, row: &Row, area: Rect, y: u16, targets: &mut Targets, z: u8) {
    let from = app
        .footnote_marks
        .partition_point(|(at, len)| at.saturating_add(*len) <= row.doc.start);
    let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    for &(at, len) in app.footnote_marks[from..]
        .iter()
        .take_while(|(at, _)| *at < row.doc.end)
    {
        let clamped = at.max(row.doc.start)..at.saturating_add(len).min(row.doc.end);
        let (c0, c1) = cols_for_doc_range(row_text, row.doc.start, row.indent, &clamped);
        let x0 = area.x + c0;
        let w = c1.saturating_sub(c0).min(area.right().saturating_sub(x0));
        if w > 0 {
            targets.push(
                Action::FootnotePeek {
                    at: (x0, y),
                    byte: clamped.start,
                },
                Zone::new(x0, y, w, 1),
                z,
            );
        }
    }
}

/// Stage 4 of a row: the search hits on it, restyled over the cells their
/// bytes painted — never by splitting spans.
fn paint_matches(buf: &mut Buffer, app: &App, row: &Row, area: Rect, y: u16) {
    let Some(m) = app.matches.as_ref() else {
        return;
    };
    let text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    // Every hit on the row placed in one walk of it: a row is bounded in
    // cells, not in bytes, and a walk per hit was bytes times hits.
    let (hits, clamped): (Vec<usize>, Vec<_>) = m
        .intersecting(&row.doc)
        .map(|(i, r)| (i, r.start.max(row.doc.start)..r.end.min(row.doc.end)))
        .unzip();
    let cols = carrel_core::cols_for_doc_ranges(text, row.doc.start, row.indent, &clamped);
    for (i, (c0, c1)) in hits.into_iter().zip(cols) {
        let x0 = area.x + c0;
        let w = c1.saturating_sub(c0).min(area.right().saturating_sub(x0));
        if w == 0 {
            continue;
        }
        let style = if Some(i) == m.current {
            theme::match_current()
        } else {
            theme::match_normal()
        };
        buf.set_style(Rect::new(x0, y, w, 1), style);
    }
}

/// The frontmatter card's decoration on one of its rows.
///
/// The `╭ │ ╰` rule is DECORATION and is not in the text — the same standing
/// the table `│` separators have — painted in the two-cell gutter the node's
/// `indent` reserved at parse. Everything else here restyles or registers
/// cells the row already painted from the text, so a click, a search hit and
/// a tag button all land on the same cells.
///
/// The rule is a bracket: it turns right at the card's first row and at its
/// LAST — the block's final row in the row stream, which is not the same as
/// the row reaching its last non-blank byte when the body ends in a blank or
/// whitespace-only line. A card of one row has both ends on one row, so the
/// bracket shrinks to its rightward stroke alone: `╶`.
#[allow(clippy::too_many_arguments)]
fn paint_card_row(
    frame: &mut Frame,
    app: &App,
    node: &carrel_core::Node,
    row: &Row,
    last: bool,
    area: Rect,
    y: u16,
    targets: &mut Targets,
) {
    let start = node.doc.start as usize;
    let body = &app.doc.text[start..node.doc.end as usize];
    let first = matches!(
        row.kind,
        RowKind::Text {
            first_in_block: true,
            ..
        }
    );
    let rule = match (first, last) {
        (true, true) => '╶',
        (true, false) => '╭',
        (false, true) => '╰',
        (false, false) => '│',
    };
    let rx = area.x + node.indent.saturating_sub(2);
    let buf = frame.buffer_mut();
    if rx < area.right() {
        buf.set_stringn(rx, y, rule.to_string(), 1, theme::dim());
    }

    let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    // Paint `r` (body-relative) over this row's share of it.
    let cells = |r: std::ops::Range<usize>| -> Option<Rect> {
        let doc = (start + r.start) as u32..(start + r.end) as u32;
        let clamped = doc.start.max(row.doc.start)..doc.end.min(row.doc.end);
        if clamped.start >= clamped.end {
            return None;
        }
        let (c0, c1) = cols_for_doc_range(row_text, row.doc.start, row.indent, &clamped);
        let x = area.x.saturating_add(c0);
        let w = c1.saturating_sub(c0).min(area.right().saturating_sub(x));
        (w > 0).then(|| Rect::new(x, y, w, 1))
    };

    // The key, found on the logical line this row belongs to — a long key
    // can itself wrap, and its continuation is still key.
    let at = row.doc.start as usize - start;
    let line_start = body[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = body[line_start..]
        .find('\n')
        .map_or(body.len(), |i| line_start + i);
    let NodeKind::Metadata { format, .. } = node.kind else {
        return;
    };
    if let Some(m) = carrel_core::meta_split(&body[line_start..line_end], format) {
        if let Some(rect) = cells(line_start..line_start + m.key_end) {
            frame.buffer_mut().set_style(rect, theme::meta_key());
        }
        if let Some(rect) = cells(line_start + m.key_end..line_start + m.sep_end) {
            frame.buffer_mut().set_style(rect, theme::dim());
        }
    }

    // Each tag is a button: the tags page, open at that tag. A tag a narrow
    // row divides is a button on both of its rows. Found when the document
    // arrived (`App::card_tags`), so this is a bisection to the row's own:
    // finding them reads the whole card, and that is not a row's work.
    let from = app
        .card_tags
        .partition_point(|(r, _)| r.end <= row.doc.start);
    for (range, _) in app.card_tags[from..]
        .iter()
        .take_while(|(r, _)| r.start < row.doc.end)
    {
        let on_card = (range.start as usize).saturating_sub(start)
            ..(range.end as usize).saturating_sub(start);
        if let Some(rect) = cells(on_card) {
            targets.push(
                Action::TagOpen(range.start),
                Zone::new(rect.x, rect.y, rect.width, 1),
                Z_DOC,
            );
        }
    }
}

/// The styled run covering `at`, and where it ends within the row.
///
/// Works over anything with a doc range — inline style runs for prose,
/// semantic tokens for code. Stops at the NEXT run's start even when `at` is
/// unstyled, or a styled run later in the row would be painted plain.
fn run_at<T>(
    runs: &[T],
    at: u32,
    row_end: u32,
    plain: Style,
    style_of: impl Fn(&T) -> Style,
) -> (Style, u32)
where
    T: HasDocRange,
{
    let run = runs
        .iter()
        .find(|r| r.range().start <= at && at < r.range().end);
    let end = match run {
        Some(r) => r.range().end.min(row_end),
        None => runs
            .iter()
            .find(|r| r.range().start > at)
            .map_or(row_end, |r| r.range().start.min(row_end)),
    };
    (run.map_or(plain, style_of), end)
}

/// The one thing `run_at` needs from a run: where it sits in doc space.
trait HasDocRange {
    fn range(&self) -> &std::ops::Range<u32>;
}
impl HasDocRange for carrel_core::Inline {
    fn range(&self) -> &std::ops::Range<u32> {
        &self.doc
    }
}
impl HasDocRange for carrel_core::Token {
    fn range(&self) -> &std::ops::Range<u32> {
        &self.doc
    }
}

fn paint_scrollbar(frame: &mut Frame, app: &App, area: Rect) {
    // Painted from the SAME geometry the mouse hit-testing uses
    // (`keys::thumb_geometry`), so users grab exactly what they see, and the
    // thumb touches the bottom of the bar at the bottom of the document.
    let total = app.layout.total_rows();
    let (top, len) = crate::keys::thumb_geometry(area.height, total, app.view.scroll_row);

    // Match ticks — the overview ruler (Q8). Derived per frame from match
    // BYTE offsets: block row start plus a byte-fraction estimate within the
    // block, O(1) per match. Cell-of-a-40-row-track precision is what the
    // eye can use; nothing display-shaped is ever stored.
    let mut tick = vec![false; area.height as usize];
    if let Some(m) = &app.matches
        && area.height > 0
        && total > 1
    {
        for r in &m.ranges {
            let b = app.doc.block_at_doc(carrel_core::DocByte(r.start));
            let node = app.doc.node_for_block(b);
            let bytes = u64::from(node.doc.end.saturating_sub(node.doc.start)).max(1);
            let h = u64::from(app.layout.content_height(&app.doc, b).saturating_sub(1));
            let within = u64::from(r.start.saturating_sub(node.doc.start)) * h / bytes;
            let row = app.layout.row_start(b) + u32::try_from(within).unwrap_or(0);
            let cell = u64::from(row) * u64::from(area.height - 1) / u64::from(total - 1);
            if let Some(t) = tick.get_mut(usize::try_from(cell).unwrap_or(0)) {
                *t = true;
            }
        }
    }

    let notch = heading_notches(app, area.height);

    let buf = frame.buffer_mut();
    for dy in 0..area.height {
        let (sym, style) = if dy >= top && dy < top.saturating_add(len) {
            ("█", theme::marker())
        } else if tick[dy as usize] {
            ("·", theme::lamp())
        } else if notch[dy as usize] {
            // A section starts here. A notch in the track rather than a
            // mark beside it: the bar is one column and stays one column.
            ("┤", theme::dim())
        } else {
            ("│", theme::dim())
        };
        buf.set_stringn(area.x, area.y + dy, sym, 1, style);
    }
}

/// Which cells of a scrollbar `height` tall hold the start of a section.
///
/// The bar already shows where the matches are; this shows where the
/// document's parts are, so "about two thirds down, just past the third
/// section" is something a reader can see before they drag.
///
/// Sparse on purpose. A track where every cell is a notch says nothing, so
/// only the top levels are marked, and the level is lowered until the
/// notches take at most a third of the track — H1 and H2, else H1 alone,
/// else none. And none at all for a document that fits the window: there is
/// nowhere to scroll to.
fn heading_notches(app: &App, height: u16) -> Vec<bool> {
    let mut out = vec![false; usize::from(height)];
    let total = app.layout.total_rows();
    if height < 3 || total <= u32::from(height) {
        return out;
    }
    let headings: Vec<(u8, u32)> = app
        .headings()
        .into_iter()
        // A heading inside a collapsed section has no row of its own.
        .filter(|b| app.layout.height(*b) > 0)
        .filter_map(|b| match app.doc.node_for_block(b).kind {
            NodeKind::Heading { level } => Some((level, app.layout.row_start(b))),
            _ => None,
        })
        .collect();
    let budget = usize::from(height) / 3;
    let Some(level) = [2u8, 1]
        .into_iter()
        .find(|l| (1..=budget).contains(&headings.iter().filter(|(h, _)| h <= l).count()))
    else {
        return out;
    };
    for (_, row) in headings.iter().filter(|(h, _)| *h <= level) {
        let cell = u64::from(*row) * u64::from(height - 1) / u64::from(total - 1);
        if let Some(n) = out.get_mut(usize::try_from(cell).unwrap_or(usize::MAX)) {
            *n = true;
        }
    }
    out
}

/// Search feedback owns its columns before the query or filename is fitted.
fn paint_query_status(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    targets: &mut Targets,
    input: &str,
    feedback: &str,
    compact: &str,
) {
    let buf = frame.buffer_mut();
    buf.set_style(area, theme::status());
    let left = fold_lamp(buf, app, area, targets);
    let stop = paint_launcher(buf, app, area, targets);
    let room = stop.saturating_sub(left);
    let feedback = if display_width(input)
        .saturating_add(display_width(feedback))
        .saturating_add(1)
        <= room
        || (feedback == "no matches" && room >= 16)
    {
        feedback
    } else {
        compact
    };
    let feedback = crate::layout::tail_text(feedback, room);
    // The search prompt IS the search pane: a click on what is being typed
    // is inside it, not beside it, and must not cancel it.
    if app.pane() == Some(Pane::Search) {
        targets.push(
            Action::Absorb,
            Zone::new(left, area.y, stop.saturating_sub(left), 1),
            Z_OVERLAY,
        );
    }
    let right = stop.saturating_sub(display_width(&feedback));
    let query = crate::layout::tail_text(input, right.saturating_sub(left + 1));
    buf.set_stringn(
        left,
        area.y,
        query,
        usize::from(right.saturating_sub(left)),
        theme::status(),
    );
    buf.set_stringn(
        right,
        area.y,
        feedback,
        usize::from(stop.saturating_sub(right)),
        theme::status(),
    );
}

fn paint_status(frame: &mut Frame, app: &App, area: Rect, targets: &mut Targets) {
    let left = match &app.mode {
        Mode::Search { input, dir, .. } => {
            let prefix = match dir {
                crate::action::Direction::Forward => '/',
                crate::action::Direction::Backward => '?',
            };
            format!("{prefix}{input}")
        }
        // A one-shot note (a failed follow, an external URL) outranks the
        // filename until the next action clears it.
        Mode::Normal => app.note.clone().unwrap_or_else(|| app.path.clone()),
    };
    if app.searching() || (app.matches.is_some() && app.selected_link.is_none()) {
        let count = app.matches.as_ref().map_or(0, carrel_core::Matches::len);
        let (feedback, compact) = if let Some((i, n)) = app
            .matches
            .as_ref()
            .and_then(carrel_core::Matches::position)
        {
            (format!("{i} of {n}"), format!("{i}/{n}"))
        } else if matches!(&app.mode, Mode::Search { input, .. } if input.is_empty()) {
            // An empty prompt has searched for nothing yet.
            (String::new(), String::new())
        } else {
            (
                match count {
                    0 => "no matches".to_string(),
                    1 => "1 match".to_string(),
                    n => format!("{n} matches"),
                },
                count.to_string(),
            )
        };
        paint_query_status(frame, app, area, targets, &left, &feedback, &compact);
        return;
    }
    let buf = frame.buffer_mut();
    buf.set_style(area, theme::status());
    let lx = fold_lamp(buf, app, area, targets);
    // The launcher takes the last column before anything else is placed, so
    // the status text is measured against what is left rather than painted
    // over it.
    let stop = paint_launcher(buf, app, area, targets);
    let y = area.y;

    // What the row holds is decided in one place, in one order of giving
    // way (`status::row`); the paint only places it. Display width
    // throughout, never a scalar count — a link's destination and a user's
    // filename can both carry CJK or emoji.
    let row = crate::status::row(app, &left, stop.saturating_sub(lx));
    let mut x = paint_status_icons(buf, app, (lx, y), row.icons, targets);

    let rx = stop.saturating_sub(crate::status::width(&row.right, crate::status::SEP));
    let mut cx = rx;
    for (i, chip) in row.right.iter().enumerate() {
        if i > 0 {
            put(buf, &mut cx, y, stop, crate::status::SEP, theme::status());
        }
        let w = display_width(&chip.text);
        if let Some(action) = chip.action {
            targets.push(action, Zone::new(cx, y, w, 1), Z_CHROME);
        }
        put(buf, &mut cx, y, stop, &chip.text, theme::status());
    }

    // The trail: the documents behind this one, nearest last, each a button
    // back to itself.
    let text_stop = if row.right.is_empty() {
        stop
    } else {
        rx.saturating_sub(1)
    };
    for chip in &row.trail {
        let w = display_width(&chip.text);
        if let Some(action) = chip.action {
            targets.push(action, Zone::new(x, y, w, 1), Z_CHROME);
        }
        put(buf, &mut x, y, text_stop, &chip.text, theme::dim());
        put(
            buf,
            &mut x,
            y,
            text_stop,
            crate::status::TRAIL_SEP,
            theme::dim(),
        );
    }
    buf.set_stringn(
        x,
        y,
        &row.left,
        usize::from(text_stop.saturating_sub(x)),
        theme::status(),
    );
}

/// The icons at the head of the reader's status row, when `show`. Returns
/// where the text after them starts.
fn paint_status_icons(
    buf: &mut ratatui::buffer::Buffer,
    app: &App,
    at: (u16, u16),
    show: bool,
    targets: &mut Targets,
) -> u16 {
    // The icons at the head of the row: the way back to the file list, and
    // the way back and forward along the trail. They are optional — a long
    // filename in a small pane keeps its name and loses them — and the
    // arrows are only there once there is a trail, so a reader who has
    // opened one document sees the row they always saw.
    // The two arrows come as a pair: once there is a trail at all, both are
    // drawn, and the one with nowhere to go is dim and does nothing. A lone
    // `›` in front of a name reads as a separator, not as a button.
    let trail = !app.history.is_empty() || !app.future.is_empty();
    let icons: Vec<(&str, Option<Action>)> = [
        Some(("\u{2302}", Some(Action::GoHome))),
        trail.then_some((
            "\u{2039}",
            (!app.history.is_empty()).then_some(Action::Back),
        )),
        trail.then_some((
            "\u{203a}",
            (!app.future.is_empty()).then_some(Action::Forward),
        )),
    ]
    .into_iter()
    .flatten()
    .collect();
    // `status::row` budgeted these cells; the two must agree.
    debug_assert_eq!(
        u16::try_from(icons.len() * 2).ok(),
        Some(crate::status::icons_width(app))
    );
    let (lx, y) = at;
    let mut x = lx;
    if show {
        for (glyph, action) in icons {
            match action {
                Some(action) => {
                    buf.set_stringn(x, y, glyph, 1, theme::lamp());
                    targets.push(action, Zone::new(x, y, 1, 1), Z_CHROME);
                }
                None => {
                    buf.set_stringn(x, y, glyph, 1, theme::dim());
                }
            }
            x += 2;
        }
    }
    x
}

/// The `≡` at the right end of the status row: the visible, left-clickable
/// way into the global menu.
///
/// It is load-bearing for the whole click-first pivot. Right-click alone
/// would leave every global command undiscoverable to exactly the reader
/// this design is for — someone who arrived at a terminal because an agent
/// lives there, and who is looking for a menu because that is what software
/// has. Returns the column the status text must stop before.
///
/// It always works: with a pane up it sits above the scrim, and `update`
/// lets the menu REPLACE the pane, so the launcher is never a dead button.
fn paint_launcher(
    buf: &mut ratatui::buffer::Buffer,
    app: &App,
    area: Rect,
    targets: &mut Targets,
) -> u16 {
    let x = area.right().saturating_sub(1);
    if x <= area.x {
        return area.right();
    }
    buf.set_stringn(x, area.y, "\u{2261}", 1, theme::lamp());
    targets.push(
        Action::MenuOpen {
            at: (x, area.y),
            byte: None,
        },
        Zone::new(x, area.y, 1, 1),
        lamp_z(app),
    );
    // One cell of air, so the launcher never touches the text beside it.
    x.saturating_sub(1)
}

/// An open footnote peek: the whole footnote in a box by its mark.
///
/// The menu's border vocabulary and the menu's layer — it is drawn over the
/// document and owns its rectangle, so a click on the text inside it does
/// not reach the text behind it. Its rows are the footnote's own rows of
/// `Document::text`, painted by the reader's own stages: style runs, links
/// and footnote marks as buttons, search hits. Everything else in it is
/// decoration — borders, label, markers, bars, the "more" count.
fn paint_peek(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(peek) = &app.peek else { return };
    let area = frame.area();
    let z = peek.zone(&app.doc, app.peek_fit(), area.width, app.peek_page());
    if !crate::peek::is_drawn(z) {
        return; // no room to say anything; the next action closes it
    }
    targets.push(Action::Absorb, z, Z_MENU);
    let inner = usize::from(z.w - 2);
    {
        let buf = frame.buffer_mut();
        let bar = "\u{2500}".repeat(inner);
        buf.set_stringn(
            z.x,
            z.y,
            format!("\u{256d}{bar}\u{256e}"),
            usize::from(z.w),
            theme::status(),
        );
        // A label longer than the box keeps its closing bracket: cut in the
        // middle of the name, it ran into the corner and read as broken.
        let room = inner.saturating_sub(3);
        let label = if carrel_core::display_width(&peek.label) as usize > room {
            let mut kept = String::new();
            for c in peek.label.chars() {
                if carrel_core::display_width(&kept) as usize
                    + carrel_core::display_width(c.encode_utf8(&mut [0; 4])) as usize
                    + 2
                    > room
                {
                    break;
                }
                kept.push(c);
            }
            format!("{kept}\u{2026}]")
        } else {
            peek.label.clone()
        };
        buf.set_stringn(z.x + 2, z.y, format!(" {label} "), inner - 1, theme::dim());
        let last = z.y + z.h - 1;
        buf.set_stringn(
            z.x,
            last,
            format!("\u{2570}{bar}\u{256f}"),
            usize::from(z.w),
            theme::status(),
        );
        for y in z.y + 1..last {
            buf.set_stringn(z.x, y, "\u{2502}", 1, theme::status());
            buf.set_stringn(z.x + z.w - 1, y, "\u{2502}", 1, theme::status());
            buf.set_stringn(z.x + 1, y, " ".repeat(inner), inner, theme::status());
        }
    }
    let view = peek.view(&app.doc, app.peek_fit(), area.width, app.peek_page());
    // The text column: a cell of air inside each border, above the button
    // row.
    let text = Rect::new(z.x + 2, z.y + 1, z.w - 4, z.h - 3);
    let inset = peek.inset(&app.doc);
    let first = peek.first_block(&app.doc);
    for (dy, line) in view.lines.iter().enumerate() {
        let Some(row) = &line.row else { continue };
        let y = text.y + u16::try_from(dy).unwrap_or(u16::MAX);
        if y >= text.bottom() {
            break;
        }
        // The definition's own inset comes off every row: the footnote
        // starts at the box's edge, and what is nested in it keeps its
        // nesting.
        let mut row = row.clone();
        row.indent = row.indent.saturating_sub(inset);
        if paint_peek_math(frame, app, &row, line.nth, inset, text, y) {
            continue;
        }
        paint_peek_row(frame, app, &row, first, inset, text, y, targets);
    }
    // The long way round, on the box's last inner row — and beside it, for
    // a footnote longer than the box, `↑/↓` as two buttons doing what the
    // keys do while the box is up (`App::peek_key`), and how much of the
    // footnote it is not showing. The arrows are what tell a keyboard
    // reader the keys are the box's; the footer says it again.
    let y = z.y + z.h - 2;
    let label = "[ go to it ]";
    let w = u16::try_from(label.len()).unwrap_or(u16::MAX);
    let mut room = text.width;
    if w + 4 <= z.w {
        let x = z.x + z.w - 2 - w;
        frame
            .buffer_mut()
            .set_stringn(x, y, label, usize::from(w), theme::button());
        targets.push(Action::PeekGo, Zone::new(x, y, w, 1), Z_MENU);
        room = room.saturating_sub(w + 1);
    }
    if let Some(more) = crate::peek::more(&view) {
        // `more` is this view's overflow, and a box too small to draw has
        // already returned: these are the box's keys, by `Peek::scrolls`.
        debug_assert!(app.peek_scrolls().is_some());
        paint_peek_scroll(frame.buffer_mut(), targets, &more, text.x, y, room);
    }
}

/// A long footnote box's `↑/↓` — two buttons doing what `↑` and `↓` do
/// while it is up (`App::peek_key`) — and its count, from `x` on row `y`
/// in `room` cells. `↑/↓ 74 more`, else `↑↓ 74 more`, else the arrows
/// alone: in a narrow box the count gives way whole, never cut mid-word,
/// and the buttons stay.
fn paint_peek_scroll(
    buf: &mut Buffer,
    targets: &mut Targets,
    more: &str,
    mut x: u16,
    y: u16,
    room: u16,
) {
    let right = x.saturating_add(room);
    let w = carrel_core::display_width(more);
    let (sep, count) = if w.saturating_add(4) <= room {
        ("/", true)
    } else if w.saturating_add(3) <= room {
        ("", true)
    } else {
        ("/", false)
    };
    let up = Action::PeekScroll(-1);
    push_button(buf, targets, &mut x, y, right, "\u{2191}", up, Z_MENU);
    put(buf, &mut x, y, right, sep, theme::dim());
    let down = Action::PeekScroll(1);
    push_button(buf, targets, &mut x, y, right, "\u{2193}", down, Z_MENU);
    if count {
        put(buf, &mut x, y, right, " ", theme::dim());
        put(buf, &mut x, y, right, more, theme::dim());
    }
}

/// A card view's rule: the decoration row between two cards (anchored away
/// from the block's own start, which is where its trailing gap rows sit).
/// `indent` is where the card starts in `area`; `max` caps the rule's width.
/// Shared by the page and the footnote peek.
fn paint_card_rule(
    buf: &mut Buffer,
    node: &Node,
    row: &Row,
    area: Rect,
    y: u16,
    indent: u16,
    max: u16,
) {
    if row.doc.start == node.doc.start {
        return;
    }
    let x = area.x + indent;
    let w = area.right().saturating_sub(x).min(max);
    buf.set_stringn(x, y, "─".repeat(w as usize), w as usize, theme::dim());
}

/// A card's gutter label — body value rows only. The column is recovered
/// from `cell_starts`: the greatest cell start at or before this row's, mod
/// the column count, names the header cell whose text becomes the (dim,
/// truncated) label. `indent` is where the card starts in `area`; the
/// gutter is what the row's own indent holds beyond it. Shared by the page
/// and the footnote peek.
fn paint_card_label(
    buf: &mut Buffer,
    app: &App,
    node: &Node,
    row: &Row,
    area: Rect,
    y: u16,
    indent: u16,
) {
    let NodeKind::Table { cols, cell_starts } = &node.kind else {
        return;
    };
    let RowKind::Text {
        continued: false, ..
    } = row.kind
    else {
        return;
    };
    let ncols = cols.len();
    let header_end = cell_starts.get(ncols).copied().unwrap_or(node.doc.end);
    if row.doc.start < header_end {
        return;
    }
    // Rank of the greatest cell_start <= row.doc.start. Defensive
    // `saturating_sub`: `partition_point` returning 0 would mean
    // `cell_starts[0] != node.doc.start`, which never happens today, but
    // this must not underflow if that ever changes.
    let idx = cell_starts
        .partition_point(|&cs| cs <= row.doc.start)
        .saturating_sub(1);
    let c = idx % ncols;
    let ls = cell_starts[c] as usize;
    let le = if c + 1 < ncols {
        cell_starts[c + 1] as usize
    } else {
        header_end as usize
    };
    let label = app.doc.text[ls..le.max(ls)].trim_end();
    let gutter = row.indent.saturating_sub(indent) as usize;
    let avail = gutter.saturating_sub(2);
    let (nx, _) = buf.set_stringn(area.x + indent, y, label, avail, theme::dim());
    if usize::from(carrel_core::display_width(label)) > avail {
        buf.set_stringn(nx, y, "…", 1, theme::dim());
    }
}

/// The card legend's separators: a `·` in the middle of the three
/// synthetic spaces before each header cell, found by BYTE, and painted only
/// on the row that holds both that gap and the cell after it. Counting
/// columns from the line start, as the column view does, is only right on
/// the first row — the bug that left every wrapped legend row without its
/// separators. Shared by the page and the footnote peek.
fn paint_legend_seps(buf: &mut Buffer, app: &App, node: &Node, row: &Row, area: Rect, y: u16) {
    let NodeKind::Table { cols, cell_starts } = &node.kind else {
        return;
    };
    let text = app.doc.text.as_bytes();
    let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    for &next in cell_starts.iter().take(cols.len()).skip(1) {
        // A missing header cell starts at the line end with no gap
        // before it; only a real three-space gap gets a separator.
        let gap = next.saturating_sub(3);
        if next < 3 || !text[gap as usize..next as usize].iter().all(|&b| b == b' ') {
            continue;
        }
        let mid = gap + 1;
        // Both sides on this row: never a dangling `·` at a break.
        if mid < row.doc.start || next >= row.doc.end {
            continue;
        }
        let (x0, _) =
            carrel_core::cols_for_doc_range(row_text, row.doc.start, row.indent, &(mid..mid + 1));
        let x = area.x.saturating_add(x0);
        if x < area.right() {
            buf.set_stringn(x, y, "·", 1, theme::quote_bar());
        }
    }
}

/// A table's column separators: a dim `│` in the middle of each 2-cell gap,
/// painted over synthetic padding, counted from `x0` (where the row's first
/// column is painted) and `offset` cells scrolled. `stop_at_wrap` stops at
/// the row's end — a wrapped row's columns no longer line up. Shared by the
/// page and the footnote peek.
#[allow(clippy::too_many_arguments)]
fn paint_column_seps(
    buf: &mut Buffer,
    app: &App,
    cols: &[u16],
    row: &Row,
    (area, y): (Rect, u16),
    x0: u16,
    offset: u32,
    stop_at_wrap: bool,
) {
    let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    let row_w = carrel_core::display_width(row_text);
    let mut cum = 0u32;
    for w in cols.iter().take(cols.len().saturating_sub(1)) {
        cum = cum.saturating_add(u32::from(*w));
        let off = cum.saturating_add(1); // the middle of the 3-cell gap
        cum = cum.saturating_add(3);
        if stop_at_wrap && off >= u32::from(row_w) {
            break; // this visual row wrapped before the gap
        }
        if off < offset {
            continue;
        }
        let x = x0.saturating_add(u16::try_from(off - offset).unwrap_or(u16::MAX));
        if x < area.right() {
            buf.set_stringn(x, y, "│", 1, theme::quote_bar());
        }
    }
}

/// The mark at the end of a row the core cut mid-run, at `x`, the cell
/// after its text — shared by the page and the footnote peek, so a word cut
/// in the box says so exactly as it does on the page.
///
/// 3'. The hyphen of a word divided to fill this row. Decoration, like the
///     bullet: it is in no text, so search, selection and copy never see
///     it, and it is painted dim so it does not pass for a hyphen the
///     author wrote. The core reserved its cell.
///
/// 3''. A run with no break in it — a hash, a token — cut because it is
///      wider than the row. Not a hyphen: a hyphen in a URL is a character
///      somebody types back in. Decoration in the cell the core reserved,
///      like the hyphen, so it is in no text either.
fn paint_cut_mark(buf: &mut Buffer, row: &Row, x: u16, area: Rect, y: u16) {
    let RowKind::Text { hyphen, split, .. } = row.kind else {
        return;
    };
    let mark = if hyphen {
        "-"
    } else if split {
        SPLIT_MARK
    } else {
        return;
    };
    if x < area.right() {
        buf.set_stringn(x, y, mark, 1, theme::dim());
    }
}

/// Line `nth` of a math block's drawing in the footnote box, as the page
/// draws it (`paint_math`): the same art, chosen by the same ladder at the
/// width the box gives it. `false` for any other row.
fn paint_peek_math(
    frame: &mut Frame,
    app: &App,
    row: &Row,
    nth: u16,
    inset: u16,
    area: Rect,
    y: u16,
) -> bool {
    let node = app.doc.node_for_block(row.block);
    if !matches!(node.kind, NodeKind::Math) || !matches!(row.kind, RowKind::Decoration) {
        return false;
    }
    let avail = area.width.saturating_add(inset).saturating_sub(node.indent);
    let Some(art) = app.math_art.get(&row.block) else {
        return false;
    };
    let chosen = match app.math_form(row.block, avail) {
        crate::app::MathForm::Display => &art.display,
        crate::app::MathForm::Inline => &art.inline,
        crate::app::MathForm::Source => return false,
    };
    if let Some(line) = chosen.rows.get(usize::from(nth)) {
        let x = area.x + row.indent.min(area.width.saturating_sub(1));
        let w = area.right().saturating_sub(x);
        frame
            .buffer_mut()
            .set_stringn(x, y, line, usize::from(w), theme::marker());
    }
    true
}

/// One row of a footnote inside the peek box, already shifted by the
/// definition's inset: `area.x + row.indent` is where its text starts.
#[allow(clippy::too_many_arguments)]
fn paint_peek_row(
    frame: &mut Frame,
    app: &App,
    row: &Row,
    first: BlockIdx,
    inset: u16,
    area: Rect,
    y: u16,
    targets: &mut Targets,
) {
    let node = app.doc.node_for_block(row.block);
    let buf = frame.buffer_mut();
    // A table in the footnote is laid out as the page lays one out at this
    // width (`peek::Peek::rows`): aligned when it fits, cards when it does
    // not. The box cannot pan, so column mode does not apply here.
    let table = match &node.kind {
        NodeKind::Table { cols, .. } => Some(cols),
        _ => None,
    };
    let cards =
        table.is_some() && crate::layout::table_overflows(node, area.width.saturating_add(inset));
    let card_x = node.indent.saturating_sub(inset);
    if let RowKind::Decoration = row.kind {
        if cards {
            paint_card_rule(buf, node, row, area, y, card_x, area.width);
        }
        return;
    }
    // Quote bars inside the footnote; a quote around the whole definition
    // is the page's context, not the footnote's.
    let bar = node.alert.map_or_else(theme::quote_bar, theme::alert);
    for &col in node.quote_cols.iter().filter(|&&c| c >= inset) {
        let x = area.x + (col - inset);
        if x < area.right() {
            buf.set_stringn(x, y, "\u{2502}", 1, bar);
        }
    }
    if let RowKind::Text {
        first_in_block,
        continued,
        ..
    } = row.kind
    {
        // A marker inside the footnote paints into the room its row left
        // for it. The first block's marker is the `[^name]: ` label, which
        // is on the border already.
        if first_in_block
            && row.block != first
            && let Some(p) = node.prefix.as_ref()
        {
            let x = area.x + row.indent.saturating_sub(p.width);
            if x < area.right() {
                buf.set_stringn(x, y, &*p.text, usize::from(p.width), theme::marker());
            }
        }
        if continued && matches!(node.kind, NodeKind::CodeBlock { .. }) {
            let x = area.x + row.indent.saturating_sub(carrel_core::CONTINUATION_COLS);
            if x < area.right() {
                buf.set_stringn(x, y, "\u{21b3} ", 2, theme::dim());
            }
        }
    }
    let header_end = match &node.kind {
        NodeKind::Table { cols, cell_starts } => {
            cell_starts.get(cols.len()).copied().unwrap_or(node.doc.end)
        }
        _ => node.doc.start,
    };
    let base = match &node.kind {
        NodeKind::Heading { level } => theme::heading(*level),
        NodeKind::AlertLabel { kind } => theme::alert(*kind).add_modifier(Modifier::BOLD),
        NodeKind::Image { .. } => theme::dim(),
        // A table's header is bold, as on the page.
        NodeKind::Table { .. } if row.doc.start < header_end => {
            Style::default().add_modifier(Modifier::BOLD)
        }
        _ => Style::default(),
    };
    if cards {
        paint_card_label(buf, app, node, row, area, y, card_x);
    }
    let x = paint_text(buf, app, row.block, row, area, y, base);
    paint_cut_mark(buf, row, x, area, y);
    if let Some(cols) = table
        && let RowKind::Text { continued, .. } = row.kind
    {
        if cards && row.doc.start < header_end {
            paint_legend_seps(buf, app, node, row, area, y);
        } else if !cards && !continued {
            let x0 = area.x.saturating_add(row.indent);
            paint_column_seps(buf, app, cols, row, (area, y), x0, 0, true);
        }
    }
    // The buttons on the row, on the box's layer and pushed after its
    // `Absorb`, so they are what a click inside the box finds.
    let row_text = &app.doc.text[row.doc.start as usize..row.doc.end as usize];
    for inline in node.inlines.iter().filter(|i| i.link.is_some()) {
        let clamped = inline.doc.start.max(row.doc.start)..inline.doc.end.min(row.doc.end);
        if clamped.start >= clamped.end {
            continue;
        }
        let (c0, c1) = cols_for_doc_range(row_text, row.doc.start, row.indent, &clamped);
        let x0 = area.x + c0;
        let w = c1.saturating_sub(c0).min(area.right().saturating_sub(x0));
        if let (Some(id), true) = (inline.link, w > 0) {
            targets.push(Action::LinkOpen(id.0), Zone::new(x0, y, w, 1), Z_MENU);
        }
    }
    if matches!(node.kind, NodeKind::Image { .. }) {
        targets.push(
            Action::ImageOpen(Some(row.block)),
            Zone::new(area.x, y, area.width, 1),
            Z_MENU,
        );
    }
    push_footnote_marks(app, row, area, y, targets, Z_MENU);
    paint_matches(frame.buffer_mut(), app, row, area, y);
}

/// An open menu: a box anchored where the pointer was.
///
/// The geometry is `Menu::zone`, in the pure layer, so a GTK frontend flips
/// and clamps its own popup by the same rule. Everything here is the
/// drawing: the existing border vocabulary, the accelerator column, and one
/// target per pickable row.
fn paint_menu(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let Some(menu) = &app.menu else { return };
    let area = frame.area();
    let room = app.menu_rows().min(area.height);
    let z = menu.zone(area.width, room);
    if z.w < 4 || z.h < 3 {
        small_panel(frame, targets, "menu", Action::MenuClose);
        return;
    }
    // The box owns its rectangle: a click on a gap, a greyed row or the
    // border must not reach whatever is behind it.
    targets.push(Action::Absorb, z, Z_MENU);
    let buf = frame.buffer_mut();

    let inner = usize::from(z.w.saturating_sub(2));
    let bar = "\u{2500}".repeat(inner);
    buf.set_stringn(
        z.x,
        z.y,
        format!("\u{256d}{bar}\u{256e}"),
        z.w as usize,
        theme::status(),
    );
    buf.set_stringn(
        z.x,
        z.y + z.h - 1,
        format!("\u{2570}{bar}\u{256f}"),
        z.w as usize,
        theme::status(),
    );

    let accel_dx = menu.accel_dx(z.w);
    let rows = usize::from(z.h - 2);
    let first = menu.first(area.width, room);
    for (offset, item) in menu.items.iter().skip(first).take(rows).enumerate() {
        let i = first + offset;
        let y = z.y + 1 + u16::try_from(offset).unwrap_or(u16::MAX);
        let lit = menu.selected == Some(i);
        let style = if lit {
            theme::selected()
        } else if item.pickable() {
            theme::status()
        } else {
            // A gap and a greyed row paint the same: both are rows you
            // cannot land on, and dim is what that looks like.
            theme::dim()
        };
        buf.set_stringn(z.x, y, "\u{2502}", 1, theme::status());
        buf.set_stringn(z.x + z.w - 1, y, "\u{2502}", 1, theme::status());
        // The whole inner row carries the selection, so the lit band is a
        // band rather than a word with gaps in it.
        buf.set_stringn(z.x + 1, y, " ".repeat(inner), inner, style);
        if item.action.is_none() {
            continue; // a gap is a blank line, CUA §3.5.5, not a rule
        }
        let show_accel = display_width(item.label).saturating_add(3) <= accel_dx.saturating_sub(1);
        let label_w = if show_accel {
            usize::from(accel_dx.saturating_sub(3))
        } else {
            inner.saturating_sub(2)
        };
        buf.set_stringn(z.x + 2, y, item.label, label_w, style);
        if show_accel {
            buf.set_stringn(
                z.x + accel_dx,
                y,
                item.accel,
                usize::from(z.w.saturating_sub(accel_dx + 1)),
                if lit { style } else { theme::dim() },
            );
        }
        if item.pickable() {
            targets.push(
                Action::MenuPick(u32::try_from(i).unwrap_or(u32::MAX)),
                Zone::new(z.x + 1, y, z.w.saturating_sub(2), 1),
                Z_MENU,
            );
        }
    }
    if z.w >= 8 {
        let close_x = z.x + z.w - 4;
        buf.set_stringn(close_x, z.y, " × ", 3, theme::button());
        targets.push(Action::MenuClose, Zone::new(close_x, z.y, 3, 1), Z_MENU);
        if first > 0 {
            buf.set_stringn(z.x + 1, z.y, " ↑ ", 3, theme::button());
            targets.push(Action::MenuMove(-1), Zone::new(z.x + 1, z.y, 3, 1), Z_MENU);
        }
        if first + rows < menu.items.len() {
            let y = z.y + z.h - 1;
            buf.set_stringn(z.x + 1, y, " ↓ ", 3, theme::button());
            targets.push(Action::MenuMove(1), Zone::new(z.x + 1, y, 3, 1), Z_MENU);
        }
    }
}

/// When the hints are hidden, the status row's left edge shows the folded,
/// darkened lamp — `╰○` — which is both the state and the "turn me back on"
/// affordance (clicking it, or `H`, re-lights it). Returns the x where the
/// status text starts.
fn fold_lamp(
    buf: &mut ratatui::buffer::Buffer,
    app: &App,
    area: Rect,
    targets: &mut Targets,
) -> u16 {
    if app.hints {
        return area.x;
    }
    let width = area.width.saturating_sub(2).min(3);
    if width == 0 {
        return area.x;
    }
    let label = if width < 3 { "○" } else { "╰○ " };
    buf.set_stringn(area.x, area.y, label, usize::from(width), theme::dim());
    // The folded lamp is the only way back to the hints by pointer, so it
    // registers exactly as the lit one does.
    targets.push(
        Action::HintsToggle,
        Zone::new(area.x, area.y, width, 1),
        lamp_z(app),
    );
    area.x + width
}

/// The layer the lamp and a pane's footer chips register on: above the
/// scrim while a pane is up, because they are the pane's — its footer
/// names it (`◎ settings`) and offers only what it does — and the lamp
/// "works from ANY state" (`update`), folded on the status row or lit on
/// the footer. Everything else on those rows is chrome beside the pane.
fn lamp_z(app: &App) -> u8 {
    if app.pane().is_some() {
        Z_OVERLAY
    } else {
        Z_CHROME
    }
}

/// A pane's own hints, painted where a pane names its keys — its bottom
/// border, the notes pane's title. Every hint that names a key is a button
/// doing what the key does: the hints are the footer's own tables
/// (`footer::of`), so the honesty test that presses each key through the
/// real dispatcher covers these buttons too. `↑/↓` is two buttons, the up
/// one through [`crate::keymap::upward`]. Prose (`type to filter`) is plain.
///
/// The border used to say `I close` and `↵ jump` as text: it looked like a
/// row of keys to click and none of it answered a click.
pub(crate) fn paint_hint_run(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    x: &mut u16,
    y: u16,
    right: u16,
    hints: &[crate::keymap::Hint],
    z: u8,
) {
    for (i, h) in hints.iter().enumerate() {
        if i > 0 {
            put(buf, x, y, right, " · ", theme::status());
        }
        let Some(action) = h.click else {
            put(buf, x, y, right, h.key, theme::status());
            put(buf, x, y, right, " ", theme::status());
            put(buf, x, y, right, h.label, theme::status());
            continue;
        };
        if h.key == "↑/↓"
            && let Some(up) = crate::keymap::upward(action)
        {
            push_button(buf, targets, x, y, right, "↑", up, z);
            put(buf, x, y, right, "/", theme::status());
            push_button(buf, targets, x, y, right, "↓", action, z);
            put(buf, x, y, right, " ", theme::status());
            put(buf, x, y, right, h.label, theme::status());
            continue;
        }
        let from = *x;
        put(buf, x, y, right, h.key, theme::button_key());
        put(buf, x, y, right, " ", theme::button());
        put(buf, x, y, right, h.label, theme::button());
        let w = x.saturating_sub(from).min(right.saturating_sub(from));
        targets.push(action, Zone::new(from, y, w, 1), z);
    }
}

/// A card's bottom border: `└ `, an optional count, then the pane's hints
/// as buttons ([`paint_hint_run`]), on a rule the width of the card.
fn paint_pane_foot(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    app: &App,
    card: Rect,
    lead: &str,
) {
    let y = card.bottom().saturating_sub(1);
    let w = usize::from(card.width);
    buf.set_stringn(card.x, y, "─".repeat(w), w, theme::status());
    let right = card.right();
    let mut x = card.x;
    put(buf, &mut x, y, right, "└ ", theme::status());
    if !lead.is_empty() {
        put(buf, &mut x, y, right, lead, theme::status());
        put(buf, &mut x, y, right, " · ", theme::status());
    }
    let room = usize::from(right.saturating_sub(x).saturating_sub(1));
    let hints = pane_foot_hints(crate::footer::of(app).hints, room);
    paint_hint_run(buf, targets, &mut x, y, right, &hints, Z_OVERLAY);
    put(buf, &mut x, y, right, " ", theme::status());
}

/// The hints a pane's border has room for: whole hints, dropped right to
/// left as the footer drops them, with a trailing close hint (`esc …`)
/// pinned so it goes last — it is the one a reader stuck in a pane needs.
/// When even that does not fit, nothing: the border's `×` still closes,
/// and a clipped `esc clo` would only say less than nothing.
fn pane_foot_hints(hints: &[crate::keymap::Hint], room: usize) -> Vec<crate::keymap::Hint> {
    use carrel_core::display_width;
    let width = |run: &[crate::keymap::Hint]| -> usize {
        run.iter()
            .map(|h| usize::from(display_width(h.key)) + 1 + usize::from(display_width(h.label)))
            .sum::<usize>()
            + 3 * run.len().saturating_sub(1)
    };
    let mut run = hints.to_vec();
    let pinned = run.last().is_some_and(|h| h.key == "esc");
    while !run.is_empty() && width(&run) > room {
        if pinned && run.len() > 1 {
            run.remove(run.len() - 2);
        } else {
            run.pop();
        }
    }
    run
}

/// Advance-and-paint for the footer's segments: writes `s` at `*x`, clipped
/// to the row, and moves `*x` past it.
pub(crate) fn put(
    buf: &mut ratatui::buffer::Buffer,
    x: &mut u16,
    y: u16,
    right: u16,
    s: &str,
    style: Style,
) {
    if *x >= right {
        return;
    }
    buf.set_stringn(*x, y, s, (right - *x) as usize, style);
    *x += carrel_core::display_width(s);
}

/// The lamplight row: `╭● word   key label   key label ` — the footer spec
/// §1/§4, with every hint painted as a button rather than as a phrase.
///
/// A hint that names a key is a **chip**: one cell of padding either side,
/// the status bar's surface under it, the key lit. Chips sit one bare cell
/// apart, so the row reads as a strip of buttons and not as a sentence with
/// keys in it — which is what `░ j/k scroll · spc page ░` was, and what the
/// reader this design is for (spec §1) could not tell was clickable. A hint
/// with no key (`click anything`) is a sentence and paints as one, in dim.
///
/// Elision trims WHOLE hints right-to-left (a pinned trailing `h` hint
/// survives longest), then the chips' padding, then the mode word — never a
/// cut inside a hint. Colours are theme slots only: lamp for the bulb,
/// wordmark for the mode word, `button`/`button_key` for the chips, dim for
/// a sentence.
fn paint_footer(frame: &mut Frame, app: &App, area: Rect, targets: &mut Targets) {
    use carrel_core::display_width;
    let f = crate::footer::of(app);
    let w = area.width as usize;
    let pinned = f.hints.last().is_some_and(|h| h.key == "h");
    let shown = |keep: usize| -> Vec<crate::keymap::Hint> {
        if pinned && keep >= 1 {
            let mut v: Vec<_> = f.hints[..keep - 1].to_vec();
            v.push(*f.hints.last().unwrap());
            v
        } else {
            f.hints[..keep].to_vec()
        }
    };
    let is_chip = |h: &crate::keymap::Hint| h.click.is_some();
    // The gap before a hint: two sentences keep their ` · `; anything next to
    // a chip gets the one bare cell that separates one button from the next.
    let gap = |prev: &crate::keymap::Hint, h: &crate::keymap::Hint| -> usize {
        if is_chip(prev) || is_chip(h) { 1 } else { 3 }
    };
    let width_of = |keep: usize, pad: bool, word: bool| -> usize {
        let mut n = 2; // ╭●
        if word {
            n += 1 + display_width(f.word) as usize;
        }
        let hints = shown(keep);
        if !hints.is_empty() {
            n += 2;
            for (i, h) in hints.iter().enumerate() {
                if i > 0 {
                    n += gap(&hints[i - 1], h);
                }
                n += display_width(h.key) as usize + 1 + display_width(h.label) as usize;
                if pad && is_chip(h) {
                    n += 2;
                }
            }
        }
        n
    };
    let (mut keep, mut pad, mut word) = (f.hints.len(), true, true);
    while keep > 0 && width_of(keep, pad, word) > w {
        keep -= 1;
    }
    if width_of(keep, pad, word) > w {
        pad = false;
    }
    if width_of(keep, pad, word) > w {
        word = false;
    }
    let hints = shown(keep);

    let buf = frame.buffer_mut();
    let right = area.right();
    let mut x = area.x;
    let lamp = format!("{}{}", f.arm, f.bulb);
    let lamp_x = x;
    put(buf, &mut x, area.y, right, &lamp, theme::lamp());
    // The lamp was hit-tested by a hardcoded "bottom row, first three cells"
    // in the event loop. It is a painted thing; it registers like one.
    targets.push(
        Action::HintsToggle,
        Zone::new(lamp_x, area.y, x.saturating_sub(lamp_x), 1),
        lamp_z(app),
    );
    if word {
        put(buf, &mut x, area.y, right, " ", Style::default());
        put(buf, &mut x, area.y, right, f.word, theme::wordmark());
    }
    if !hints.is_empty() {
        put(buf, &mut x, area.y, right, "  ", Style::default());
        for (i, h) in hints.iter().enumerate() {
            if i > 0 {
                let sep = if gap(&hints[i - 1], h) == 1 {
                    " "
                } else {
                    " · "
                };
                put(buf, &mut x, area.y, right, sep, theme::dim());
            }
            let Some(action) = h.click else {
                // A sentence, not a button: no surface, no zone.
                put(buf, &mut x, area.y, right, h.key, theme::lamp());
                put(buf, &mut x, area.y, right, " ", Style::default());
                put(buf, &mut x, area.y, right, h.label, theme::dim());
                continue;
            };
            // The zone is recorded BY the walk that paints it. Re-deriving
            // where a hint landed would mean reimplementing the elision
            // ladder above, backwards — which is the whole argument for a
            // registry rather than an inverse. The padding is part of the
            // button: a click on a chip's edge is a click on the chip.
            let from = x;
            if pad {
                put(buf, &mut x, area.y, right, " ", theme::button());
            }
            put(buf, &mut x, area.y, right, h.key, theme::button_key());
            put(buf, &mut x, area.y, right, " ", theme::button());
            put(buf, &mut x, area.y, right, h.label, theme::button());
            if pad {
                put(buf, &mut x, area.y, right, " ", theme::button());
            }
            // A pane's footer is the pane's own: its chips stay live above
            // the scrim, while the lamp beside them is chrome like any other.
            targets.push(
                action,
                Zone::new(from, area.y, x.saturating_sub(from), 1),
                lamp_z(app),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The home screen
// ---------------------------------------------------------------------------

/// Box-drawing rather than a figlet font: every glyph is single-width, so it
/// cannot misalign the way a block font can, and it matches the `│` quote bars
/// the reader already paints.
/// The lamplight splash: the good desk lamp — the one that stays on when
/// everything else moves — lighting the name. Rows 2–4 are the wall plus
/// this pool; the middle row seats the word inside it.
const SPLASH_POOL: &str = "░░░░░░░░░░░░░░░░░";
/// The desk the lamp stands on — a carrel is a desk, so the post gets one.
/// `┷` joins the light post to a heavy tabletop; the width is the splash's.
const SPLASH_DESK: &str = "┷━━━━━━━━━━━━━━━━━━";
const TAGLINE: &str = "a quiet place to read your markdown";

// Splash width (wall 2 + pool 17, measured with `display_width` and asserted
// in the tests) and the smallest terminal that earns the banner now live in
// `home.rs`, because `home::list_geometry` needs them to say where the file
// list starts — and hit-testing inverts that same function.
use crate::home::{BANNER_MIN_COLS, BANNER_MIN_ROWS, SPLASH_W};

/// The continue-reading band: what you were in the middle of, from the state
/// file, numbered so a click and the number key reach the same row. Returns
/// the row the file list starts on.
fn paint_resume(frame: &mut Frame, home: &Home, area: Rect, mut y: u16) -> u16 {
    let shown = usize::from(crate::home::visible_resume(
        area.width,
        area.height,
        home.resume_shown(),
    ));
    if shown > 0 {
        let buf = frame.buffer_mut();
        buf.set_stringn(
            area.x + 1,
            y,
            "continue reading",
            area.width as usize,
            theme::dim(),
        );
        y += 1;
        for (i, r) in home.resume.iter().take(shown).enumerate() {
            let name = r.path.file_name().map_or_else(
                || r.path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            buf.set_stringn(area.x, y, format!("{} ", i + 1), 3, theme::selected());
            buf.set_stringn(
                area.x + 2,
                y,
                &name,
                area.width.saturating_sub(24) as usize,
                Style::default(),
            );
            let right = match r.minutes_left {
                Some(m) => format!("{}%  ·  {m} min left", r.percent),
                None => format!("{}%", r.percent),
            };
            let rw = u16::try_from(right.chars().count()).unwrap_or(0);
            buf.set_stringn(
                area.right().saturating_sub(rw + 1),
                y,
                &right,
                rw as usize,
                theme::dim(),
            );
            y += 1;
        }
        y += 1;
    }
    y
}

fn draw_home(frame: &mut Frame, app: &App, home: &Home, targets: &mut Targets) {
    let area = frame.area();
    let banner = area.width >= BANNER_MIN_COLS && area.height >= BANNER_MIN_ROWS;
    let mut y = area.y;

    {
        let buf = frame.buffer_mut();
        if banner {
            // Three styles, all existing palette slots, so every theme
            // lights the lamp correctly: wood arm, amber glow, brand word.
            let x = area.x + 1;
            buf.set_stringn(x, y, "╭──", 3, theme::dim());
            buf.set_stringn(x + 3, y, "●", 1, theme::lamp());
            y += 1;
            for row in 0..3u16 {
                buf.set_stringn(x, y, "│ ", 2, theme::dim());
                if row == 1 {
                    buf.set_stringn(x + 2, y, "░░░░", 4, theme::lamp());
                    buf.set_stringn(x + 6, y, "  carrel  ", 10, theme::wordmark());
                    buf.set_stringn(x + 16, y, "░░░", 3, theme::lamp());
                } else {
                    buf.set_stringn(x + 2, y, SPLASH_POOL, 17, theme::lamp());
                }
                y += 1;
            }
            buf.set_stringn(x, y, SPLASH_DESK, SPLASH_W as usize, theme::dim());
            y += 1;
            buf.set_stringn(x, y, TAGLINE, area.width as usize, theme::dim());
            y += 2;
        } else if crate::home::header_rows(area.width, area.height) > 0 {
            buf.set_stringn(area.x, y, "carrel", area.width as usize, theme::wordmark());
            y += 1;
        }

        y += 1; // the path row, painted below where the buffer is free again
    }
    paint_path_row(
        frame,
        home,
        Rect::new(area.x, y - 1, area.width, 1),
        targets,
    );

    y = paint_resume(frame, home, area, y);

    // The list rect comes from `home::list_geometry`, NOT from the `y` this
    // function happened to paint to — because `Home::row_at` inverts that same
    // function to turn a click into a file. Two derivations would drift and
    // every click would land on the wrong row.
    let (list_top, list_h) =
        crate::home::list_geometry(area.width, area.height, app.hints, home.resume_shown());
    debug_assert_eq!(
        y, list_top,
        "the header painted to row {y} but list_geometry says {list_top}"
    );
    let chrome = if App::show_hints(area.height, app.hints) {
        2
    } else {
        1
    };
    let list_bottom = area.bottom().saturating_sub(chrome);
    let list = Rect::new(area.x, list_top, area.width, list_h);
    if home.mode == HomeMode::Search {
        paint_hits(frame, home, list);
    } else if let Some((list_w, px, pw)) = crate::home::preview_split(area.width, home.show_preview)
        .filter(|_| !home.filtered.is_empty())
    {
        // A wide window shares itself: the list, and beside it the head of
        // whichever document the highlight is on. The split is
        // `home::preview_split`, the one derivation.
        paint_entries(
            frame,
            home,
            Rect::new(area.x, list_top, list_w, list_h),
            targets,
        );
        paint_preview(
            frame,
            home,
            Rect::new(area.x + px, list_top, pw, list_h),
            targets,
        );
    } else {
        paint_entries(frame, home, list, targets);
    }
    paint_home_status(
        frame,
        app,
        home,
        Rect::new(area.x, list_bottom, area.width, 1),
        targets,
    );
    if App::show_hints(area.height, app.hints) {
        paint_footer(
            frame,
            app,
            Rect::new(area.x, list_bottom + 1, area.width, 1),
            targets,
        );
    }

    if home.mode == HomeMode::Picker {
        paint_picker(frame, home, pane_area(frame, app), targets);
    }
}

/// The active root as a row of buttons: `↑  ~ / Work / carrel / docs`.
///
/// This line has always been here — the root is shown so the precedence rule
/// (explicit argument > saved root > current directory) is never a mystery.
/// It is the one thing on the home screen that already says where you are,
/// so it is the natural thing to make say where you are going.
///
/// **The zones are recorded, not inverted.** Where a segment lands depends on
/// the lengths of the segments before it, which is the data being drawn — the
/// rule from `action.rs`. Elision drops whole segments from the LEFT and
/// marks the cut with `…`, because the deep end is the part you are in and
/// the part you navigate from.
/// The width of the separator painted AFTER `prev`: the filesystem root is
/// spelled `/` and is its own separator, so a segment after it takes one
/// bare cell rather than ` / ` — which would paint the root as `/ / tmp`,
/// and did, in the README demo, until someone looked at the frame.
fn sep_width(prev: &crate::home::Crumb) -> u16 {
    if prev.label == "/" { 1 } else { 3 }
}

fn paint_path_row(frame: &mut Frame, home: &Home, area: Rect, targets: &mut Targets) {
    use carrel_core::display_width;

    if area.width < 4 {
        return;
    }
    let crumbs = crate::home::crumbs(&home.root);
    let up = home.parent().is_some();
    let right = area.right();
    let buf = frame.buffer_mut();
    let mut x = area.x + 1;

    if up {
        // The parent is usually one segment to the left on this very row —
        // but not when the row has been elided, and not when that segment is
        // long and the eye has to hunt for it. One fixed target, always in
        // the same place, is worth the two cells.
        let from = x;
        put(buf, &mut x, area.y, right, "↑", theme::lamp());
        targets.push(
            Action::HomeUp,
            Zone::new(
                from,
                area.y,
                x.saturating_sub(from).min(right.saturating_sub(from)),
                1,
            ),
            Z_CHROME,
        );
    }
    put(buf, &mut x, area.y, right, "  ", Style::default());

    // How many segments fit, counting from the deep end. `sep` is the ` / `
    // between two of them; the `…` replaces everything dropped.
    let budget = right.saturating_sub(x);
    let mut keep = 0usize;
    let mut used = 0u16;
    for (i, c) in crumbs.iter().enumerate().rev() {
        // The ` / ` that precedes this segment, and the `…` that will stand
        // in for everything still to its left. Reserving the ellipsis is the
        // easy thing to forget: without it the budget is one cell too
        // generous and the DEEPEST segment — the one this whole row exists
        // to show — is the one that gets clipped off the right edge.
        let sep = if i == 0 { 0 } else { sep_width(&crumbs[i - 1]) };
        let ellipsis = u16::from(i > 0);
        let want = display_width(&c.label) + sep;
        if used + want + ellipsis > budget {
            break;
        }
        used += want;
        keep += 1;
    }
    let first = crumbs.len().saturating_sub(keep.max(1));
    if first > 0 {
        put(buf, &mut x, area.y, right, "…", theme::dim());
    }
    for (i, c) in crumbs.iter().enumerate().skip(first) {
        // A separator before every segment except the very first one, and
        // never doubled after the `…`, which already reads as a break.
        if i > first || (first > 0 && i == first) {
            let sep = if i > 0 && crumbs[i - 1].label == "/" {
                // The root is its own separator: `/ tmp`, not `/ / tmp`.
                " "
            } else {
                " / "
            };
            put(buf, &mut x, area.y, right, sep, theme::dim());
        }
        let from = x;
        // The last segment is where you are; the rest are where you can go.
        let style = if i + 1 == crumbs.len() {
            theme::wordmark()
        } else {
            theme::dim()
        };
        put(buf, &mut x, area.y, right, &c.label, style);
        targets.push(
            Action::HomeCrumb(i),
            Zone::new(
                from,
                area.y,
                x.saturating_sub(from).min(right.saturating_sub(from)),
                1,
            ),
            Z_CHROME,
        );
    }
}

fn paint_entries(frame: &mut Frame, home: &Home, area: Rect, targets: &mut Targets) {
    if area.height == 0 {
        return;
    }
    let buf = frame.buffer_mut();

    if home.filtered.is_empty() {
        paint_empty_list(buf, home, area, targets);
        return;
    }

    // The window comes from `home::window_first`, which `Home::row_at`
    // inverts — and which scrolls only when the selection would fall off it,
    // so a click never drags the list out from under the pointer.
    let h = area.height as usize;
    let first = crate::home::window_first(home.top, home.selected, home.filtered.len(), h);
    // Two dim columns at the right of each row, when there is room for
    // them: how far through the document you are, and when it was written.
    // The second is what makes "the one the agent just wrote" findable
    // without reading a single name.
    let meta = area.width >= crate::home::META_MIN_COLS;
    let name_w =
        area.width
            .saturating_sub(2)
            .saturating_sub(if meta { crate::home::META_W + 2 } else { 0 });
    let now = std::time::SystemTime::now();
    for (row, &idx) in home.filtered.iter().skip(first).take(h).enumerate() {
        let y = area.y + row as u16;
        let e = &home.entries[idx];
        if meta {
            let right = area.x + area.width;
            let when = crate::home::ago(now, e.mtime);
            let when_w = display_width(&when).min(10);
            buf.set_stringn(right - when_w, y, &when, usize::from(when_w), theme::dim());
            let read = home
                .reading
                .get(&e.path)
                .map_or("", |r| crate::home::progress_label(r.permille));
            let read_w = display_width(read);
            buf.set_stringn(
                right.saturating_sub(12 + read_w),
                y,
                read,
                usize::from(read_w),
                theme::dim(),
            );
        }
        let shown = crate::layout::tail_text(&home.label_for(e), name_w);
        let is_sel = first + row == home.selected;
        let style = if is_sel {
            theme::selected()
        } else {
            Style::default()
        };
        if is_sel {
            buf.set_stringn(area.x, y, "▸ ", 2, theme::selected());
        }
        buf.set_stringn(area.x + 2, y, &shown, usize::from(name_w), style);
    }
}

/// A file list with nothing in it, saying why and what would change that.
fn paint_empty_list(
    buf: &mut ratatui::buffer::Buffer,
    home: &Home,
    area: Rect,
    targets: &mut Targets,
) {
    // Dead ends say what opens them: an empty library offers the picker,
    // a starved filter offers to clear itself. Both ride actions the
    // footer already teaches, so the buttons cannot lie.
    if home.scanning {
        buf.set_stringn(
            area.x + 2,
            area.y,
            "Looking…",
            area.width as usize,
            theme::dim(),
        );
    } else if home.entries.is_empty() {
        let mut x = area.x + 2;
        let right = area.x + area.width;
        put(
            buf,
            &mut x,
            area.y,
            right,
            "Nothing to read here. ",
            theme::dim(),
        );
        push_button(
            buf,
            targets,
            &mut x,
            area.y,
            right,
            "[ choose a folder ]",
            Action::PickerOpen,
            Z_CHROME,
        );
        put(buf, &mut x, area.y, right, "  or  ", theme::dim());
        // An empty folder is the likeliest place a first run lands —
        // someone who ran `carrel` to see what it was, somewhere with
        // no markdown in it. The one thing carrel can always offer
        // there is something to read.
        push_button(
            buf,
            targets,
            &mut x,
            area.y,
            right,
            "[ show me how carrel works ]",
            Action::WelcomeOpen,
            Z_CHROME,
        );
    } else {
        let mut x = area.x + 2;
        let right = area.x + area.width;
        put(
            buf,
            &mut x,
            area.y,
            right,
            "No file matches that filter. ",
            theme::dim(),
        );
        push_button(
            buf,
            targets,
            &mut x,
            area.y,
            right,
            "[ clear ]",
            Action::HomeKey(crate::action::SearchKey::Cancel),
            Z_CHROME,
        );
    }
}

/// The head of the selected document, beside the list.
///
/// Plain text, dim: it is a glance at what the file is, not a reading of it
/// — Enter is one key away. The rectangle is registered as absorbing, so a
/// click on the preview is not a click on the list row that happens to share
/// its screen row.
fn paint_preview(frame: &mut Frame, home: &Home, area: Rect, targets: &mut Targets) {
    if area.width < 8 || area.height == 0 {
        return;
    }
    targets.push(
        Action::Absorb,
        Zone::new(
            area.x.saturating_sub(1),
            area.y,
            area.width + 1,
            area.height,
        ),
        Z_CHROME,
    );
    let buf = frame.buffer_mut();
    for dy in 0..area.height {
        buf.set_stringn(area.x - 1, area.y + dy, "│", 1, theme::dim());
    }
    let x = area.x + 1;
    let w = usize::from(area.width.saturating_sub(2));
    let selected = home
        .filtered
        .get(home.selected)
        .and_then(|&i| home.entries.get(i));
    // Only the preview OF the highlighted document: while the next one is
    // being read, the pane is blank rather than showing the last one under
    // a different name.
    let Some(preview) = home
        .preview
        .as_ref()
        .filter(|p| selected.is_some_and(|e| e.path == p.path && e.mtime == p.mtime))
    else {
        return;
    };
    if preview.text.is_none() {
        buf.set_stringn(x, area.y, "this file cannot be previewed", w, theme::dim());
        return;
    }
    for (dy, line) in preview
        .lines
        .iter()
        .take(usize::from(area.height))
        .enumerate()
    {
        let y = area.y + u16::try_from(dy).unwrap_or(u16::MAX);
        buf.set_stringn(x, y, line, w, theme::dim());
    }
}

/// Content-search results: file, right-aligned count, then the first
/// matching line dimmed underneath — two rows per hit.
fn paint_hits(frame: &mut Frame, home: &Home, area: Rect) {
    if area.height == 0 {
        return;
    }
    let buf = frame.buffer_mut();
    if home.hits.is_empty() {
        let msg = if home.query.is_empty() {
            "Type to search inside every file here."
        } else if home.grep_done {
            "No file contains that."
        } else {
            "Searching…"
        };
        buf.set_stringn(area.x + 2, area.y, msg, area.width as usize, theme::dim());
        return;
    }
    let per = 2usize; // name row + context row
    let visible = (area.height as usize / per).max(1);
    let first =
        crate::home::window_first(home.hit_top, home.hit_selected, home.hits.len(), visible);
    for (i, hit) in home.hits.iter().skip(first).take(visible).enumerate() {
        let y = area.y + u16::try_from(i * per).unwrap_or(u16::MAX);
        let shown = hit
            .path
            .strip_prefix(&home.root)
            .unwrap_or(&hit.path)
            .display()
            .to_string();
        let is_sel = first + i == home.hit_selected;
        let style = if is_sel {
            theme::selected()
        } else {
            Style::default()
        };
        if is_sel {
            buf.set_stringn(area.x, y, "▸ ", 2, theme::selected());
        }
        let count = format!(" {:>4}", hit.count);
        let cw = u16::try_from(count.chars().count()).unwrap_or(0);
        let name_w = area.width.saturating_sub(2 + cw);
        buf.set_stringn(
            area.x + 2,
            y,
            crate::layout::tail_text(&shown, name_w),
            name_w as usize,
            style,
        );
        buf.set_stringn(
            area.right().saturating_sub(cw),
            y,
            &count,
            cw as usize,
            style,
        );
        if y + 1 < area.bottom() {
            buf.set_stringn(
                area.x + 4,
                y + 1,
                &hit.first_line,
                area.width.saturating_sub(4) as usize,
                theme::dim(),
            );
        }
    }
}

fn paint_home_status(frame: &mut Frame, app: &App, home: &Home, area: Rect, targets: &mut Targets) {
    let left = match home.mode {
        // A note outranks the filter's or the search's echo until the next
        // edit, which clears it: Enter on a row that cannot be opened said
        // nothing here.
        HomeMode::Filter | HomeMode::Search if home.note.is_some() => {
            home.note.clone().unwrap_or_default()
        }
        HomeMode::Filter => format!("filter: {}", home.filter),
        HomeMode::Normal => home.note.clone().unwrap_or_default(),
        HomeMode::Picker => "choose a folder".into(),
        HomeMode::Search => format!("search: {}", home.query),
    };
    if matches!(home.mode, HomeMode::Search | HomeMode::Filter) {
        let count = if home.mode == HomeMode::Search {
            home.hits.len()
        } else {
            home.filtered.len()
        };
        let busy = home.mode == HomeMode::Search && !home.grep_done;
        // An empty query searches nothing: no count and no `searching…`,
        // which it said for as long as the prompt stayed empty.
        let idle = home.mode == HomeMode::Search && home.query.is_empty();
        let feedback = if idle {
            String::new()
        } else if busy {
            format!("{count} searching…")
        } else if home.mode == HomeMode::Search && home.grep_capped {
            // Stopped at the cap: say so, as the tags page and `L` do.
            format!("first {count} matching files")
        } else {
            format!("{count} file{}", if count == 1 { "" } else { "s" })
        };
        let compact = if idle {
            String::new()
        } else if busy {
            format!("{count}…")
        } else if home.mode == HomeMode::Search && home.grep_capped {
            format!("{count}+")
        } else {
            count.to_string()
        };
        paint_query_status(frame, app, area, targets, &left, &feedback, &compact);
        return;
    }
    let mut right = format!("{} of {}", home.filtered.len(), home.entries.len());
    if home.scanning {
        right.push_str("   ⟳ scanning…");
    }
    if home.unreadable > 0 {
        let _ = write!(right, "   {} unreadable", home.unreadable);
    }
    // The way out, in words. The reader's status row has said `q quit` since
    // the click-first release; the home screen — the screen a bare `carrel`
    // opens on, and so the first one a beginner ever sees — said nothing at
    // all, and with `hints = false` or a narrow window there was no `≡` and
    // no hint row either: literally nothing on screen naming the exit.
    right.push_str("   T theme · q quit");

    let buf = frame.buffer_mut();
    buf.set_style(area, theme::status());
    let lx = fold_lamp(buf, app, area, targets);
    // A note too long for the row gives way as the reader's does: whole
    // clauses, then words, and an ellipsis whenever it was cut.
    let room = area.right().saturating_sub(lx + 2);
    let clauses = crate::status::clauses(&left);
    let left = match clauses
        .iter()
        .find(|c| carrel_core::display_width(c) <= room)
    {
        Some(fits) => (*fits).to_string(),
        None => crate::status::shorten(clauses.last().unwrap_or(&""), room),
    };
    buf.set_stringn(lx, area.y, &left, usize::from(room), theme::status());
    // The home screen gets the same launcher as the reader — it is the one
    // affordance that says a menu exists at all, and a reader who has not
    // opened a file yet is the one most likely to need it. Keep it visible
    // even when the filename or status text must clip.
    let stop = paint_launcher(buf, app, area, targets);
    // Display width, never a scalar count — the same rule as the reader's
    // status row, where a wide filename or URL once collided with the count.
    let rw = carrel_core::display_width(&right);
    let rx = stop.saturating_sub(rw);
    if rx > lx + carrel_core::display_width(&left) {
        buf.set_stringn(rx, area.y, &right, rw as usize, theme::status());
        // Registered where the paint put them, the reader's rule exactly.
        let mut button = |word: &str, action: Action| {
            if let Some(at) = right.find(word) {
                let dx = carrel_core::display_width(&right[..at]);
                let w = carrel_core::display_width(word);
                targets.push(action, Zone::new(rx + dx, area.y, w, 1), Z_CHROME);
            }
        };
        button("T theme", Action::ThemeCycle);
        button("q quit", Action::Quit);
    }
}

/// The breadcrumb band: the section path on row 0, a rule on row 1. Only
/// when [`App::band`] — the same predicate that reserved the rows, so paint
/// and geometry cannot disagree. The crumb aligns with the prose column
/// (`text_x`) and fits the measure; the rule spans the full text area, the
/// wide edge, because it separates chrome from content.
///
/// Every painted segment registers itself, so a click jumps to that heading
/// and hover lights it — the path row's shape, one screen down.
fn paint_breadcrumb(frame: &mut Frame, app: &App, text: Rect, targets: &mut Targets) {
    let Some(crumb) = crate::breadcrumb::of(app, app.text_w()) else {
        return;
    };
    let buf = frame.buffer_mut();
    let rule: String = "─".repeat(text.width as usize);
    buf.set_stringn(text.x, 1, &rule, text.width as usize, theme::dim());
    if crumb.segments.is_empty() {
        return;
    }
    let right = app.text_x_now().saturating_add(app.text_w());
    let mut x = app.text_x_now();
    if crumb.elided {
        put(
            buf,
            &mut x,
            0,
            right,
            crate::breadcrumb::ELLIPSIS,
            theme::dim(),
        );
    }
    for (i, (id, t)) in crumb.segments.iter().enumerate() {
        if i > 0 {
            put(buf, &mut x, 0, right, crate::breadcrumb::SEP, theme::dim());
        }
        let from = x;
        put(buf, &mut x, 0, right, t, theme::dim());
        // Clamped to the row, as the dialog buttons are: `put` advances past
        // the clip, and a zone past the frame fails the target guard.
        let w = x.saturating_sub(from).min(right.saturating_sub(from));
        targets.push(Action::CrumbJump(*id), Zone::new(from, 0, w, 1), Z_CHROME);
    }
}

fn paint_picker(frame: &mut Frame, home: &Home, area: Rect, targets: &mut Targets) {
    // Geometry from `Home::picker_view`, which `Home::picker_row_at` inverts
    // to turn a click into a directory. One derivation, both ways. The rows,
    // the corner `✕` and the buttons register themselves as targets over the
    // box's own `Absorb`, so hover lights them and clicks land on them — the
    // same shape as every other overlay pane.
    let ((px, py, width, height), first, visible) = home.picker_view(area.width, area.height);
    let bx = Rect::new(area.x + px, area.y + py, width, height);
    let w = width;
    targets.push(Action::Absorb, Zone::new(bx.x, bx.y, w, height), Z_OVERLAY);

    let buf = frame.buffer_mut();
    // Clear underneath so the list does not show through the overlay.
    for yy in bx.y..bx.bottom() {
        buf.set_stringn(
            bx.x,
            yy,
            " ".repeat(w as usize),
            w as usize,
            Style::default(),
        );
    }
    buf.set_stringn(bx.x, bx.y, " choose a directory", w as usize, theme::dim());
    // The corner affordance a mouse user looks for first.
    if w >= 6 {
        let xx = bx.x + w - 4;
        buf.set_stringn(xx, bx.y, " ✕ ", 3, theme::dim());
        targets.push(Action::PickerCancel, Zone::new(xx, bx.y, 3, 1), Z_OVERLAY);
    }

    // The input row. The filter is right-anchored inside it, because what you
    // are typing is the END of a name and that is the part worth seeing.
    if bx.height > 1 {
        let inner = usize::from(w.saturating_sub(4));
        let typed: String = {
            let n = home.picker.typed.chars().count();
            home.picker
                .typed
                .chars()
                .skip(n.saturating_sub(inner))
                .collect()
        };
        buf.set_stringn(
            bx.x + 1,
            bx.y + 1,
            format!("› {typed}▏"),
            w.saturating_sub(1) as usize,
            theme::selected(),
        );
    }

    for (i, root) in home
        .picker
        .roots
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
    {
        let Ok(off) = u16::try_from(i - first) else {
            break;
        };
        let yy = bx.y + 2 + off;
        if yy >= bx.bottom() {
            break;
        }
        paint_picker_row(buf, targets, home, root, i, yy, bx);
    }

    // An empty list is a dead end unless it says so.
    if home.picker.roots.is_empty() && bx.height > 2 {
        buf.set_stringn(
            bx.x + 1,
            bx.y + 2,
            "  no folder matches",
            w.saturating_sub(1) as usize,
            theme::dim(),
        );
    }

    // The button row along the bottom, in place of the old trailing blank:
    // commit the highlight, or back out. Both already live in the footer;
    // this is the copy a mouse user is actually looking at.
    if height >= 4 {
        let yy = bx.y + height - 1;
        let right = bx.x + w;
        let mut x = bx.x + 1;
        put(buf, &mut x, yy, right, " ", Style::default());
        push_button(
            buf,
            targets,
            &mut x,
            yy,
            right,
            "[ open ⏎ ]",
            Action::PickerChoose,
            Z_OVERLAY,
        );
        put(buf, &mut x, yy, right, "   ", Style::default());
        push_button(
            buf,
            targets,
            &mut x,
            yy,
            right,
            "[ cancel ]",
            Action::PickerCancel,
            Z_OVERLAY,
        );
    }
}

/// One library row: registered over the box's `Absorb` so hover lights it,
/// painted with the markers that say what it is — `..` climbs, `●` is where
/// you are, `★` is a remembered place — the leaf bright, its parent dim.
fn paint_picker_row(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    home: &Home,
    root: &std::path::PathBuf,
    i: usize,
    yy: u16,
    bx: Rect,
) {
    targets.push(
        Action::PickerSelect(i),
        Zone::new(bx.x, yy, bx.width, 1),
        Z_OVERLAY,
    );
    let sel = i == home.picker.selected;
    let style = if sel {
        theme::selected()
    } else {
        Style::default()
    };
    let is_here = root == &home.picker.browsing;
    let is_up = !is_here && home.picker.browsing.parent().is_some_and(|p| p == root);
    let mark = if is_here {
        "●"
    } else if home.places.contains(root) {
        "★"
    } else {
        " "
    };
    let right = bx.x + bx.width;
    let mut x = bx.x + 1;
    put(
        buf,
        &mut x,
        yy,
        right,
        &format!("{} {mark} ", if sel { "▸" } else { " " }),
        style,
    );
    if is_up {
        put(buf, &mut x, yy, right, "..", style);
    } else {
        let full = root.display().to_string();
        let available = right.saturating_sub(x);
        // Keep “here” legible beside a long folder name. In a very small
        // picker the leading dot already marks it; give the name the room.
        let here = "  · here";
        let suffix_width = display_width(here);
        let show_here = is_here && available >= 2 * suffix_width;
        let path_width = if show_here {
            available - suffix_width
        } else {
            available
        };
        let shown = crate::layout::tail_text(&full, path_width);
        put(buf, &mut x, yy, right, &shown, style);
        if show_here {
            put(buf, &mut x, yy, right, here, theme::dim());
        }
    }
}

/// One button: painted in the button slot and registered exactly where
/// the paint put it, clamped to the row so a narrow box can never register a
/// zone past the frame the guard test measures. `hit` is the layer to
/// register under (`Z_OVERLAY` for dialogs, `Z_CHROME` for page chrome).
#[allow(clippy::too_many_arguments)]
fn push_button(
    buf: &mut ratatui::buffer::Buffer,
    targets: &mut Targets,
    x: &mut u16,
    y: u16,
    right: u16,
    label: &str,
    action: Action,
    hit: u8,
) {
    let from = *x;
    put(buf, x, y, right, label, theme::button());
    let w = x.saturating_sub(from).min(right.saturating_sub(from));
    targets.push(action, Zone::new(from, y, w, 1), hit);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{Action, Direction, SearchKey};
    use carrel_core::Document;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Modifier;

    /// **One pane at a time, for the pointer, over EVERY pane.**
    ///
    /// With any pane up, each cell of the frame is the pane's own — its
    /// rows, its blank, its footer chips — or the scrim that closes it.
    /// The one exception is the `≡`, which always works. Nothing beneath
    /// may answer a click, and nothing a click no longer reaches may light
    /// under the pointer. Then the scrim's action closes the pane and does
    /// nothing else, and `≡` over the pane replaces it with the menu —
    /// except over a note being written, which neither may throw away.
    ///
    /// Walks `every_pane_face`, which is exhaustive over `Pane`: a new pane
    /// fails to compile there until it is put through this too.
    #[test]
    #[allow(clippy::too_many_lines)] // one walk over every pane face
    fn with_any_pane_up_every_cell_is_the_panes_or_closes_it() {
        use crate::app::{Outcome, update};
        let faces = crate::footer::tests::every_pane_face;
        let mut problems = Vec::new();
        // The faces' own size, a short one, and one small enough that
        // some panes give way to the "too small" card.
        let sized = [(60, 20), (34, 9), (20, 6)].into_iter().flat_map(|(c, r)| {
            faces().into_iter().map(move |(p, f, mut a)| {
                a.on_resize(c, r);
                (p, f, a)
            })
        });
        for (pane, face, mut app) in sized {
            if pane == Pane::Menu {
                continue; // the menu's own rule: any click outside closes it
            }
            let (cols, rows) = (app.cols, app.rows);
            let face = format!("{face} at {cols}x{rows}");
            let mut painted = Painted::default();
            let mut t = Terminal::new(TestBackend::new(cols, rows)).unwrap();
            t.draw(|f| draw_full(f, &app, &mut painted, &mut HashMap::new()))
                .unwrap();
            let buf = t.backend().buffer().clone();
            let targets = &painted.targets;
            // The pane's OWN rectangle, read off the paint — not "anything
            // registered at the overlay layer", which a pane that wrongly
            // absorbed the whole frame would satisfy everywhere. The
            // lightbox, the notes pane and the "needs room" card do own the
            // frame; the search prompt owns the status row it is typed in.
            let footer = App::show_hints(rows, app.hints);
            let status_y = rows.saturating_sub(1 + u16::from(footer));
            let own =
                if app.blocked_pane().is_some() || matches!(pane, Pane::Lightbox | Pane::Notes) {
                    Some(Rect::new(0, 0, cols, rows))
                } else if pane == Pane::Search {
                    None
                } else {
                    super::pane_frame_tests::card_of(&app, &buf, &painted)
                };
            if own.is_none() && pane != Pane::Search {
                problems.push(format!("{face}: no card painted"));
                continue;
            }
            // Beside the pane, only the scrim and the chrome that stays
            // live over it: `≡`, the lamp, and the pane's own footer chips.
            let chips: Vec<Action> = crate::footer::of(&app)
                .hints
                .iter()
                .filter_map(|h| h.click)
                .collect();
            let mut bad = 0;
            for y in 0..rows {
                for x in 0..cols {
                    let hit = targets.hit(x, y).map(|h| h.action);
                    let ok = match own {
                        Some(r) if r.contains(ratatui::layout::Position::new(x, y)) => {
                            hit.is_some_and(|a| a != Action::PaneClose)
                        }
                        // The prompt's own cells, on the status row only.
                        _ if pane == Pane::Search
                            && y == status_y
                            && hit == Some(Action::Absorb) =>
                        {
                            true
                        }
                        _ => match hit {
                            Some(Action::PaneClose | Action::MenuOpen { .. }) => true,
                            Some(Action::HintsToggle) => y >= status_y,
                            Some(a) => y == rows - 1 && footer && chips.contains(&a),
                            None => false,
                        },
                    };
                    if !ok && bad < 3 {
                        problems.push(format!("{face}: ({x},{y}) answers {hit:?}"));
                        bad += 1;
                    }
                    if hit == Some(Action::PaneClose) && targets.hoverable(x, y).is_some() {
                        problems.push(format!("{face}: ({x},{y}) lights the scrim"));
                    }
                }
            }
            let anchor = app.view.anchor;
            let out = update(&mut app, Action::PaneClose);
            let draft = pane == Pane::Notes && app.notes.draft.is_some();
            if out == Outcome::Quit || app.view.anchor != anchor && pane != Pane::Search {
                problems.push(format!("{face}: closing did more than close ({out:?})"));
            }
            if draft != app.pane().is_some() {
                problems.push(format!("{face}: after a click beside it, {:?}", app.pane()));
            }
        }
        // `≡` over each pane: the menu, alone.
        for (pane, face, mut app) in faces() {
            let draft = pane == Pane::Notes && app.notes.draft.is_some();
            let at = (app.cols - 1, app.rows - 1);
            update(&mut app, Action::MenuOpen { at, byte: None });
            let want = if draft { Pane::Notes } else { Pane::Menu };
            let others = [
                app.help.is_some(),
                app.settings.is_some(),
                app.outline.is_some(),
                app.mark_list.is_some(),
                app.backlinks.is_some(),
                app.forward.is_some(),
                app.info,
                app.lightbox.is_some(),
                app.searching(),
                app.home()
                    .is_some_and(|h| h.mode == crate::home::HomeMode::Picker),
            ];
            if app.pane() != Some(want) || (!draft && others.contains(&true)) {
                problems.push(format!("{face}: \u{2261} left {:?} {others:?}", app.pane()));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    fn buffer_of(app: &App, cols: u16, rows: u16) -> Buffer {
        let mut t = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        t.backend().buffer().clone()
    }

    #[test]
    fn the_viewer_says_why_an_image_has_no_file() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("pic.png"), b"").unwrap();
        let mut app = App::new("d.md".into(), Document::parse("x"), 40, 10);
        app.file = Some(t.path().join("d.md"));
        assert_eq!(no_image_file(&app, "pic.png?raw=true"), None);
        assert_eq!(
            no_image_file(&app, "https://x/a.png"),
            Some("remote images are never fetched.")
        );
        assert_eq!(no_image_file(&app, "#x"), Some("this image names no file."));
        app.file = None;
        assert_eq!(
            no_image_file(&app, "pic.png"),
            Some("a relative path needs a document file, and this one was piped in.")
        );
    }

    #[test]
    fn spotlight_dims_every_block_but_the_centred_one() {
        // Enough paragraphs that some sit away from the middle.
        let mut src = String::new();
        for i in 0..12 {
            let _ = write!(src, "paragraph {i} of the long scroll\n\n");
        }
        let mut app = App::new("s.md".into(), Document::parse(&src), 40, 14);
        app.breadcrumb = false;
        let plain = buffer_of(&app, 40, 14);

        app.focus = true;
        app.on_resize(40, 14);
        let lit = buffer_of(&app, 40, 14);

        // Some cells dimmed, none brightened, and the text itself unmoved.
        let dims = |b: &Buffer| {
            let mut n = 0usize;
            for y in 0_u16..14 {
                for x in 0_u16..40 {
                    let cell = &b[(x, y)];
                    if cell.symbol().chars().all(char::is_whitespace) {
                        continue;
                    }
                    if cell.modifier.contains(Modifier::DIM) {
                        n += 1;
                    }
                }
            }
            n
        };
        assert_eq!(dims(&plain), 0, "off by default");
        assert!(dims(&lit) > 0, "spotlight dims something");
        let text = || (0..14).map(|y| line(&lit, y) + "\n").collect::<String>();
        assert!(text().contains("paragraph"), "content survives: {}", text());
    }

    #[test]
    fn a_folded_section_paints_its_marked_heading_and_none_of_its_body() {
        let src = "# Alpha\n\nalpha body\n\n# Beta\n\nbeta body\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 40, 10);
        app.breadcrumb = false;
        let alpha = app
            .doc
            .nodes
            .iter()
            .find(|n| {
                matches!(n.kind, NodeKind::Heading { .. })
                    && &app.doc.text[n.doc.start as usize..n.doc.end as usize] == "Alpha"
            })
            .map(|n| n.id)
            .unwrap();
        app.folded.insert(alpha);
        app.on_resize(40, 10);
        let buf = buffer_of(&app, 40, 10);
        let all: String = (0..10).map(|y| line(&buf, y) + "\n").collect();
        assert!(all.contains("Alpha"), "{all}");
        assert!(!all.contains("alpha body"), "folded body absent: {all}");
        assert!(all.contains("beta body"), "the open section still paints");
        assert!(all.contains('▸'), "the fold marker shows: {all}");
        assert!(all.contains('…'), "and the suffix: {all}");
    }

    /// The `…` trails the heading's LAST row. Placed one cell past the
    /// whole text's width on its first row, a heading that wrapped put it
    /// off the right edge and it was never drawn.
    #[test]
    fn a_folded_heading_that_wraps_ends_its_last_row_with_the_suffix() {
        let src = "# A heading long enough to wrap onto a second row here\n\nbody\n\n# Next\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 40, 10);
        app.breadcrumb = false;
        app.folded.insert(app.doc.nodes[0].id);
        app.on_resize(40, 10);
        let buf = buffer_of(&app, 40, 10);
        let rows: Vec<String> = (0..10).map(|y| line(&buf, y)).collect();
        let last = rows
            .iter()
            .find(|r| r.contains("row here"))
            .unwrap_or_else(|| panic!("the heading wraps: {rows:#?}"));
        assert!(
            !rows
                .iter()
                .any(|r| r.contains("A heading") && r.contains("row here")),
            "the fixture really wraps: {rows:#?}"
        );
        assert!(last.contains("row here …"), "{rows:#?}");
    }

    #[test]
    fn the_breadcrumb_band_paints_the_path_and_a_rule() {
        let src = "# Top\n\nintro\n\n## Mid\n\nbody one\n\nbody two\n\nbody three\n\nfour\n\nfive\n\nsix\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 40, 12);
        // Scroll until "body two" is the top visible content.
        while {
            let b = app.layout.block_at_row(app.view.scroll_row);
            let n = app.doc.node_for_block(b);
            !app.doc.text[n.doc.start as usize..n.doc.end as usize].starts_with("body two")
        } {
            let before = app.view.scroll_row;
            crate::app::update(
                &mut app,
                crate::action::Action::Scroll(crate::action::Span::Line, 1),
            );
            assert!(
                app.view.scroll_row > before,
                "test destination must be scrollable"
            );
        }
        let buf = buffer_of(&app, 40, 12);
        assert!(
            line(&buf, 0).contains("Top ▸ Mid"),
            "crumb row: {:?}",
            line(&buf, 0)
        );
        assert!(
            line(&buf, 1).contains("───"),
            "rule row: {:?}",
            line(&buf, 1)
        );
        assert!(
            !line(&buf, 1).contains("body"),
            "the rule row carries no text"
        );

        // Band off: classic geometry, blank top margin.
        app.breadcrumb = false;
        app.on_resize(40, 12);
        let buf = buffer_of(&app, 40, 12);
        assert_eq!(line(&buf, 0), "", "top margin back to blank");
    }

    fn frame_of(src: &str, cols: u16, rows: u16) -> Buffer {
        let mut app = App::new("t.md".into(), Document::parse(src), cols, rows);
        // These tests exercise text painting in classic geometry; the
        // breadcrumb band has its own tests with explicit offsets.
        app.breadcrumb = false;
        app.on_resize(cols, rows);
        buffer_of(&app, cols, rows)
    }

    fn line(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol())
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    /// `line`, in TEXT coordinates — the page margins cropped away.
    fn text_line(buf: &Buffer, y: u16) -> String {
        let full: String = (0..buf.area.width)
            .map(|x| {
                buf[(
                    x,
                    y + if buf.area.height < 12 {
                        0
                    } else {
                        crate::app::PAD_TOP
                    },
                )]
                    .symbol()
            })
            .collect();
        full.chars()
            .skip(App::side_pad(buf.area.width) as usize)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    /// A cell addressed in TEXT coordinates.
    fn tcell(buf: &Buffer, x: u16, y: u16) -> &ratatui::buffer::Cell {
        &buf[(
            x + App::side_pad(buf.area.width),
            y + if buf.area.height < 12 {
                0
            } else {
                crate::app::PAD_TOP
            },
        )]
    }

    #[test]
    fn a_wrapped_blockquote_shows_its_bar_on_every_row() {
        let buf = frame_of("> alpha beta gamma delta epsilon\n", 16, 6);
        assert!(
            text_line(&buf, 0).starts_with('│'),
            "row 0: {:?}",
            text_line(&buf, 0)
        );
        assert!(
            text_line(&buf, 1).starts_with('│'),
            "row 1: {:?}",
            text_line(&buf, 1)
        );
    }

    #[test]
    fn a_wrapped_list_item_shows_its_marker_once_and_hangs() {
        let buf = frame_of("- alpha beta gamma delta epsilon\n", 16, 6);
        assert!(
            text_line(&buf, 0).starts_with("- "),
            "row 0: {:?}",
            text_line(&buf, 0)
        );
        let second = text_line(&buf, 1);
        assert!(second.starts_with("  "), "row 1 must hang: {second:?}");
        assert!(!second.trim_start().is_empty(), "row 1 must have text");
    }

    #[test]
    fn an_ordered_marker_past_nine_reserves_four_cells() {
        // Row 1 is the block gap; the second item sits below it.
        let buf = frame_of("9. nine\n10. ten\n", 20, 8);
        assert!(
            !text_line(&buf, 1).chars().any(char::is_alphanumeric),
            "gap row holds only the scrollbar: {:?}",
            text_line(&buf, 1),
        );
        assert!(
            text_line(&buf, 2).starts_with("10. "),
            "{:?}",
            text_line(&buf, 2)
        );
    }

    #[test]
    fn a_quote_inside_a_list_item_hangs_its_bar_at_the_item_indent() {
        let buf = frame_of(
            "- item\n\n  > quoted inside, long enough to wrap around\n",
            24,
            8,
        );
        let bar_rows: Vec<String> = (0..6)
            .map(|y| text_line(&buf, y))
            .filter(|l| l.contains('│'))
            .collect();
        assert!(!bar_rows.is_empty(), "a bar must paint");
        for l in &bar_rows {
            assert!(
                l.starts_with("  │"),
                "the bar hangs at the item's indent, not the margin: {l:?}"
            );
        }
    }

    /// The page reads like a page: text inset from every edge (field note).
    #[test]
    fn the_reader_page_has_margins_on_all_four_sides() {
        use crate::app::{PAD_LEFT, PAD_TOP};
        let buf = frame_of("hello\n", 80, 24);
        // Top margin: the first row paints no text.
        assert_eq!(line(&buf, 0), "", "top margin row: {:?}", line(&buf, 0));
        // Left margin: the first line of text starts PAD_LEFT cells in.
        let first = line(&buf, PAD_TOP);
        assert!(
            first.starts_with(&format!("{}hello", " ".repeat(PAD_LEFT as usize))),
            "left margin: {first:?}"
        );
        // Bottom margin: the row above the status bar is blank; the status
        // sits above the lamplight footer, which owns the last row.
        assert_eq!(
            line(&buf, 21),
            "",
            "bottom margin row: {:?}",
            line(&buf, 21)
        );
        assert!(
            line(&buf, 22).contains("t.md"),
            "status: {:?}",
            line(&buf, 22)
        );
        assert!(
            line(&buf, 23).starts_with("╭●"),
            "footer: {:?}",
            line(&buf, 23)
        );
    }

    #[test]
    fn the_status_line_names_the_file() {
        let buf = frame_of("hello\n", 24, 4);
        assert!(
            line(&buf, 3).contains("t.md"),
            "status: {:?}",
            line(&buf, 3)
        );
    }

    /// A key nobody can see is a feature nobody has — the theme cycle must
    /// be advertised on screen, not only in `--help` (field note).
    #[test]
    fn the_status_line_advertises_the_theme_key() {
        let buf = frame_of("hello\n", 40, 4);
        assert!(
            line(&buf, 3).contains("T theme"),
            "status: {:?}",
            line(&buf, 3)
        );
    }

    #[test]
    fn a_viewport_too_small_to_lay_out_says_so_instead_of_panicking() {
        let buf = frame_of("hello\n", 4, 1);
        assert_ne!(line(&buf, 0), "");
    }

    #[test]
    fn the_current_match_is_styled_differently_from_the_others() {
        let mut app = App::new("t.md".into(), Document::parse("alpha alpha"), 20, 5);
        crate::app::update(&mut app, Action::SearchOpen(Direction::Forward));
        for c in "alpha".chars() {
            crate::app::update(&mut app, Action::SearchKey(SearchKey::Char(c)));
        }
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Accept));
        assert_eq!(app.matches.as_ref().unwrap().len(), 2);

        let buf = buffer_of(&app, 20, 5);
        assert_eq!(
            tcell(&buf, 0, 0).style().bg,
            theme::match_current().bg,
            "first is current"
        );
        assert_eq!(
            tcell(&buf, 6, 0).style().bg,
            theme::match_normal().bg,
            "second is not"
        );
    }

    #[test]
    fn table_columns_align_with_a_separator_and_a_bold_header() {
        let buf = frame_of("| a | b |\n|---|---|\n| one | two |\n", 30, 8);
        let joined: String = (0..6)
            .map(|y| text_line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!joined.contains("onetwo"), "cells collided:\n{joined}");
        // Columns pad to max-content width, so "two" starts at the same
        // column on every row, with the separator painted into the gap.
        assert!(joined.contains("a   │ b"), "header misaligned:\n{joined}");
        assert!(joined.contains("one │ two"), "row misaligned:\n{joined}");
        assert!(
            tcell(&buf, 0, 0)
                .style()
                .add_modifier
                .contains(ratatui::style::Modifier::BOLD),
            "header must be bold",
        );
        assert!(
            !tcell(&buf, 0, 2)
                .style()
                .add_modifier
                .contains(ratatui::style::Modifier::BOLD),
            "data rows must not be bold",
        );
    }

    #[test]
    fn a_match_inside_a_card_lands_on_the_value_never_on_the_gutter_label() {
        // Aligned form is `name`(5) + `description`(39) + 3 = 47 columns wide;
        // width 30 overflows it into cards. The gutter is
        // (widest header "description" = 11, + 2 = 13).min(width/3 = 10) = 10,
        // so any highlighted cell left of x=10 would be sitting on the dim
        // gutter label instead of the value text it is supposed to mark.
        const GUTTER: u16 = 10; // node.indent (0) + the gutter computed above.
        let src = "| name | description |\n|---|---|\n\
                   | alpha | a value easily long enough to overflow |\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 30, 10);
        crate::app::update(&mut app, Action::SearchOpen(Direction::Forward));
        for c in "value".chars() {
            crate::app::update(&mut app, Action::SearchKey(SearchKey::Char(c)));
        }
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Accept));
        assert_eq!(
            app.matches.as_ref().unwrap().len(),
            1,
            "one hit in the value cell"
        );

        let buf = buffer_of(&app, 30, 10);
        let is_match_bg = |bg| bg == theme::match_current().bg || bg == theme::match_normal().bg;

        let hits: Vec<(u16, u16)> = (0..buf.area.height)
            .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
            .filter(|&(x, y)| is_match_bg(buf[(x, y)].style().bg))
            .collect();
        assert!(!hits.is_empty(), "the search hit must be painted somewhere");
        for &(x, y) in &hits {
            assert!(
                x >= GUTTER,
                "match landed at x={x} y={y}, inside the gutter (< {GUTTER}); \
                 line: {:?}",
                line(&buf, y),
            );
        }
    }

    #[test]
    fn osc8_text_and_url_are_stripped_of_control_characters() {
        let app = App::new(
            "t.md".into(),
            Document::parse("[a\u{1b}b](https://e.com/x)"),
            40,
            6,
        );
        let mut t = Terminal::new(TestBackend::new(40, 6)).unwrap();
        let mut links = Vec::new();
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        assert_eq!(links.len(), 1, "{links:?}");
        assert!(
            !links[0].text.chars().any(char::is_control),
            "text leaked a control character: {:?}",
            links[0].text,
        );
        assert!(
            !links[0].text.contains('\u{1b}'),
            "the ESC byte survived: {:?}",
            links[0].text,
        );
    }

    #[test]
    fn the_help_overlay_paints_when_open_and_not_when_closed() {
        // 30 rows: tall enough that the whole reader table fits unscrolled.
        let mut app = App::new("t.md".into(), Document::parse("body text\n"), 60, 30);
        let closed = buffer_of(&app, 60, 30);
        let closed_text: String = (0..30).map(|y| line(&closed, y) + "\n").collect();
        assert!(
            !closed_text.contains("line down / up"),
            "no overlay while closed"
        );

        app.help = Some(crate::app::Help::default());
        let open = buffer_of(&app, 60, 30);
        let open_text: String = (0..30).map(|y| line(&open, y) + "\n").collect();
        assert!(
            open_text.contains("carrel — help"),
            "title painted:\n{open_text}"
        );
        assert!(open_text.contains("line down / up"), "a reader row painted");
        assert!(open_text.contains("moving"), "a group heading painted");
    }

    #[test]
    fn help_scroll_clamps_to_the_sheet_length() {
        let mut app = App::new("t.md".into(), Document::parse("body\n"), 60, 10);
        // State saturates; the painter must clamp.
        app.help = Some(crate::app::Help {
            scroll: 9999,
            filter: String::new(),
        });
        let buf = buffer_of(&app, 60, 10);
        let text: String = (0..10).map(|y| line(&buf, y) + "\n").collect();
        // The table's LAST row must be visible when scrolled past the end —
        // that is what "clamped to the tail" means. Assert on the actual
        // last entry so this test tracks the table instead of guessing at
        // what happens to sit near the bottom (it broke once when the mouse
        // group grew the table).
        let (_, last_desc, _) = crate::keymap::READER_HELP.last().unwrap();
        assert!(
            text.contains(last_desc),
            "clamped view must show the table's last row {last_desc:?}:\n{text}"
        );
    }

    #[test]
    fn typing_narrows_the_help_sheet_to_matches() {
        let mut app = App::new("t.md".into(), Document::parse("body text\n"), 60, 30);
        app.help = Some(crate::app::Help {
            scroll: 0,
            filter: "collapse".into(),
        });
        let buf = buffer_of(&app, 60, 30);
        let text: String = (0..30).map(|y| line(&buf, y) + "\n").collect();
        assert!(
            text.contains("/collapse"),
            "the title echoes the filter:\n{text}"
        );
        assert!(
            text.contains("collapse this section"),
            "the matching row survives:\n{text}"
        );
        assert!(
            !text.contains("motions"),
            "group headers drop out when filtered:\n{text}"
        );
    }

    #[test]
    fn a_help_filter_with_no_match_says_so() {
        let mut app = App::new("t.md".into(), Document::parse("body text\n"), 60, 30);
        app.help = Some(crate::app::Help {
            scroll: 0,
            filter: "zzz-no-such-key".into(),
        });
        let buf = buffer_of(&app, 60, 30);
        let text: String = (0..30).map(|y| line(&buf, y) + "\n").collect();
        assert!(text.contains("no key matches that"), "{text}");
    }

    #[test]
    fn an_empty_live_pipe_says_it_is_waiting_not_finished() {
        let mut app = App::new("(stdin — streaming…)".into(), Document::parse(""), 60, 10);
        app.streaming = true;
        app.piped = Some(String::new());
        let text = |app: &App| {
            let buf = buffer_of(app, 60, 10);
            (0..10).map(|y| line(&buf, y) + "\n").collect::<String>()
        };
        assert!(text(&app).contains("Waiting for text…"));
        app.streaming = false;
        assert!(text(&app).contains("This input is empty."));
        // A producer behind a file does not own that file's empty state.
        app.streaming = true;
        app.file = Some("empty.md".into());
        app.path = "empty.md".into();
        assert!(text(&app).contains("This file is empty."));
    }

    /// **The degraded states used to look like bugs.**
    ///
    /// An empty document painted a blank body under a status row reading
    /// `100%` — indistinguishable from a reader that failed to load. And
    /// pressing `h` in a window under 20x4 changed nothing at all, which
    /// reads as a broken key to exactly the person who needs help most.
    #[test]
    fn the_empty_and_too_small_states_say_which_they_are() {
        let buf = frame_of("", 40, 10);
        let text: String = (0..10).map(|y| line(&buf, y) + "\n").collect();
        assert!(
            text.contains("This file is empty."),
            "an empty document says so:\n{text}"
        );

        let mut app = App::new("t.md".into(), Document::parse("body"), 16, 3);
        app.help = Some(crate::app::Help::default());
        let tiny = buffer_of(&app, 16, 3);
        let tiny_text: String = (0..3).map(|y| line(&tiny, y) + "\n").collect();
        assert!(
            tiny_text.contains("moving") && tiny_text.contains('×'),
            "compact help has content and a close button:\n{tiny_text}"
        );
    }

    #[test]
    fn the_home_help_shows_home_keys() {
        let mut app = home_app(3, 60, 20);
        app.help = Some(crate::app::Help::default());
        let buf = buffer_of(&app, 60, 20);
        let text: String = (0..20).map(|y| line(&buf, y) + "\n").collect();
        // A row only the home sheet has, and one near enough the top to be
        // on a 20-row screen however many rows the sheet grows by.
        assert!(
            text.contains("continue reading"),
            "home rows painted:\n{text}"
        );
    }

    #[test]
    fn a_selection_paints_reversed_cells_and_only_those() {
        // "alpha beta" on one row; select "beta" (doc bytes 6..10).
        let mut app = App::new("t.md".into(), Document::parse("alpha beta\n"), 40, 6);
        app.selection = Some(6..10);
        let buf = buffer_of(&app, 40, 6);
        for x in 6..10u16 {
            assert!(
                tcell(&buf, x, 0)
                    .style()
                    .add_modifier
                    .contains(Modifier::REVERSED),
                "cell {x} should be reversed"
            );
        }
        for x in [0u16, 5, 10] {
            assert!(
                !tcell(&buf, x, 0)
                    .style()
                    .add_modifier
                    .contains(Modifier::REVERSED),
                "cell {x} should NOT be reversed"
            );
        }
    }

    #[test]
    fn a_selection_spanning_a_wrap_paints_on_both_rows() {
        // Width 8 → text width 7: "alpha beta" wraps after "alpha".
        let mut app = App::new("t.md".into(), Document::parse("alpha beta\n"), 8, 6);
        app.selection = Some(3..9); // "ha be" across the wrap
        let buf = buffer_of(&app, 8, 6);
        assert!(
            tcell(&buf, 3, 0)
                .style()
                .add_modifier
                .contains(Modifier::REVERSED),
            "row 0 tail selected"
        );
        assert!(
            tcell(&buf, 0, 1)
                .style()
                .add_modifier
                .contains(Modifier::REVERSED),
            "row 1 head selected"
        );
    }

    #[test]
    fn diagram_art_paints_instead_of_source_and_m_restores_it() {
        let src = "intro\n\n```mermaid\ngraph TD\n alpha-->beta\n```\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 40, 12);
        app.diagram_art.insert(
            carrel_core::BlockIdx(1),
            vec!["┌ARTBOX┐".into(), "└──────┘".into()],
        );
        app.relayout();
        let buf = buffer_of(&app, 40, 12);
        let text: String = (0..12).map(|y| line(&buf, y) + "\n").collect();
        assert!(text.contains("ARTBOX"), "art painted:\n{text}");
        assert!(!text.contains("graph TD"), "source hidden:\n{text}");

        crate::app::update(&mut app, Action::RenderedToggle);
        let buf = buffer_of(&app, 40, 12);
        let text: String = (0..12).map(|y| line(&buf, y) + "\n").collect();
        assert!(!text.contains("ARTBOX"), "art hidden after m:\n{text}");
        assert!(text.contains("graph TD"), "source restored:\n{text}");
    }

    /// A diagram a limit kept as source says so, on the row under it — the
    /// row the copy chip is on, which costs no layout. Nothing told the
    /// reader why a chart drawn yesterday was text today, and `r` did
    /// nothing to it and said nothing either.
    #[test]
    fn a_diagram_refused_for_its_size_says_so_under_the_block() {
        use crate::diagrams::Refused;

        let src = "intro\n\n```mermaid\ngraph TD\n alpha-->beta\n```\n\nafter\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 60, 14);
        let rows = |app: &App| -> Vec<String> {
            let buf = buffer_of(app, 60, 14);
            (0..14).map(|y| line(&buf, y)).collect()
        };
        assert!(
            !rows(&app).iter().any(|r| r.contains("too large")),
            "nothing is said of a block no limit touched"
        );

        app.diagram_refused
            .insert(carrel_core::BlockIdx(1), Refused::TooLarge);
        let painted = rows(&app);
        let source = painted
            .iter()
            .position(|r| r.contains("alpha-->beta"))
            .unwrap();
        assert!(
            painted[source + 1].contains(Refused::TooLarge.caption()),
            "the caption sits on the row under the source: {painted:#?}"
        );
        assert!(
            painted[source + 1].contains("copy"),
            "beside the copy chip, not over it: {:?}",
            painted[source + 1]
        );

        // `r` says what it left alone, and with the diagrams turned to
        // text there is nothing to explain.
        crate::app::update(&mut app, Action::RenderedToggle);
        assert!(!rows(&app).iter().any(|r| r.contains("too large to draw")));
        crate::app::update(&mut app, Action::RenderedToggle);
        assert_eq!(
            app.note.as_deref(),
            Some("diagrams: drawn · 1 too large, shown as text")
        );

        // In 24 columns the caption gives way to the chip rather than
        // running under it.
        let mut narrow = App::new("t.md".into(), Document::parse(src), 24, 14);
        narrow
            .diagram_refused
            .insert(carrel_core::BlockIdx(1), Refused::Budget);
        let buf = buffer_of(&narrow, 24, 14);
        let row = (0..14)
            .map(|y| line(&buf, y))
            .find(|r| r.contains("not drawn"))
            .expect("a caption");
        let before_chip = row.split("copy").next().unwrap_or_default();
        assert!(
            row.contains("copy") && before_chip.ends_with(' '),
            "{row:?}"
        );
    }

    /// The panel's row span: (first row after the title, footer row). The
    /// document is still painted BEHIND the panel, so tests must scope their
    /// searches to it or they find the underlying heading text instead —
    /// which is exactly how this test failed on its first run.
    fn panel_rows(buf: &Buffer, title: &str) -> (u16, u16) {
        let top = (0..buf.area.height)
            .find(|y| line(buf, *y).contains(title))
            .unwrap_or_else(|| panic!("no {title} panel"));
        let bottom = (top + 1..buf.area.height)
            .find(|y| line(buf, *y).contains('└'))
            .unwrap_or_else(|| panic!("no panel footer"));
        (top + 1, bottom)
    }

    #[test]
    fn the_outline_panel_lists_headings_indented_by_level() {
        let src = "# One\n\nbody\n\n## Two Deep\n\nbody\n\n# Three\n\nbody\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 60, 20);
        crate::app::update(&mut app, Action::OutlineToggle);
        let buf = buffer_of(&app, 60, 20);
        let (top, bottom) = panel_rows(&buf, "outline");
        let rows: Vec<String> = (top..bottom).map(|y| line(&buf, y)).collect();
        let one = rows.iter().find(|l| l.contains("One")).unwrap();
        let two = rows.iter().find(|l| l.contains("Two Deep")).unwrap();
        // Compare the LABEL columns in CHARS — the document bleeds through
        // left of the panel (so leading-space counts lie), and the ▸ marker
        // is multi-byte (so `find`'s byte offsets lie too).
        let col = |l: &str, needle: &str| l[..l.find(needle).unwrap()].chars().count();
        assert!(
            col(two, "Two Deep") > col(one, "One"),
            "level 2 indents deeper: {one:?} vs {two:?}"
        );
    }

    #[test]
    fn the_outline_selected_row_is_styled_and_filter_removes_rows() {
        let src = "# Alpha\n\nbody\n\n# Beta\n\nbody\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 60, 20);
        crate::app::update(&mut app, Action::OutlineToggle);
        let buf = buffer_of(&app, 60, 20);
        let (top, bottom) = panel_rows(&buf, "outline");
        let find_y = |buf: &Buffer, needle: &str| -> u16 {
            (top..bottom)
                .find(|y| line(buf, *y).contains(needle))
                .unwrap_or_else(|| panic!("{needle} not in the panel"))
        };
        let ya = find_y(&buf, "Alpha");
        let x = u16::try_from(line(&buf, ya).find('A').unwrap()).unwrap();
        assert!(
            buf[(x, ya)].style().add_modifier.contains(Modifier::BOLD),
            "selected row styled"
        );
        let yb = find_y(&buf, "Beta");
        let xb = u16::try_from(line(&buf, yb).find('B').unwrap()).unwrap();
        assert!(
            !buf[(xb, yb)].style().add_modifier.contains(Modifier::BOLD),
            "unselected row plain"
        );

        crate::app::update(&mut app, Action::OutlineKey(SearchKey::Char('b')));
        crate::app::update(&mut app, Action::OutlineKey(SearchKey::Char('e')));
        let buf = buffer_of(&app, 60, 20);
        let (top, bottom) = panel_rows(&buf, "outline");
        let panel: String = (top..bottom).map(|y| line(&buf, y) + "\n").collect();
        assert!(!panel.contains("Alpha"), "filtered out:\n{panel}");
        assert!(panel.contains("Beta"));
    }

    #[test]
    fn wikilinks_emit_osc8_only_when_resolved_and_as_file_uris() {
        let mut app = App::new(
            "t.md".into(),
            Document::parse("see [[Known]] and [[Unknown]] and [[Known#A part]]\n"),
            60,
            8,
        );
        app.wiki.insert(
            carrel_core::LinkId(0),
            std::path::PathBuf::from("/tmp/Known.md"),
        );
        let mut t = Terminal::new(TestBackend::new(60, 8)).unwrap();
        let mut links = Vec::new();
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        app.wiki.insert(
            carrel_core::LinkId(2),
            std::path::PathBuf::from("/tmp/Known.md"),
        );
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        assert_eq!(links.len(), 2, "the unresolved wikilink emits nothing");
        assert_eq!(links[0].url, "file:///tmp/Known.md");
        assert_eq!(links[0].text, "Known");
        assert_eq!(
            links[1].url, "file:///tmp/Known.md#A%20part",
            "a fragment goes with its file"
        );

        // A document opened by a relative path resolves its notes to
        // relative paths, and `file://Known.md` names a host.
        app.wiki.insert(
            carrel_core::LinkId(0),
            std::path::PathBuf::from("notes/Known.md"),
        );
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        let here = std::env::current_dir().unwrap();
        assert_eq!(
            links[0].url,
            format!("file://{}/notes/Known.md", here.display())
        );
    }

    /// What a terminal is handed for a link is something it can open, or
    /// nothing. A link with a scheme goes as written; a file beside the
    /// document goes as its absolute `file://` address, fragment kept; and
    /// a bare `gone.md`, a `sub/x.md` or a `#heading` — none of which a
    /// terminal can resolve against anything — went out as exactly that.
    #[test]
    fn a_hyperlink_target_is_an_address_a_terminal_can_open_or_is_not_sent() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("d2.md"), "# Sec\n").unwrap();
        std::fs::write(d.path().join("sub/x y.md"), "x\n").unwrap();
        let file = d.path().join("doc.md");
        std::fs::write(
            &file,
            "# Here\n\n[a](d2.md) [b](d2.md#sec) [c](<sub/x y.md>) [d](sub/x%20y.md#L3) \
             [gone](gone.md) [frag](#here) [nope](d2.md#nope) [up](../outside.md) \
             [web](https://e.com/p#f) [mail](mailto:a@e.com)\n",
        )
        .unwrap();
        let mut app = App::new_home(d.path().into(), vec![], 120, 12);
        app.open_path(&file).unwrap();
        let mut t = Terminal::new(TestBackend::new(120, 12)).unwrap();
        let mut links = Vec::new();
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        let root = crate::ansi::osc8_file_uri(&d.path().canonicalize().unwrap());
        let got: Vec<(String, String)> = links
            .iter()
            .map(|l| (l.text.clone(), l.url.replacen(&root, "ROOT", 1)))
            .collect();
        let want = [
            ("a", "ROOT/d2.md"),
            ("b", "ROOT/d2.md#sec"),
            ("c", "ROOT/sub/x%20y.md"),
            ("d", "ROOT/sub/x%20y.md#L3"),
            // The file is there; whether the fragment is, is the file's to say.
            ("nope", "ROOT/d2.md#nope"),
            ("web", "https://e.com/p#f"),
            ("mail", "mailto:a@e.com"),
        ]
        .map(|(t, u)| (t.to_string(), u.to_string()));
        assert!(root.starts_with("file:///"), "{root}");
        assert_eq!(got, want);
        // The ones with no hyperlink are still links to carrel.
        assert_eq!(app.doc.links.len(), 10);
    }

    fn home_app(n: usize, cols: u16, rows: u16) -> App {
        use crate::scan::Entry;
        use std::time::{Duration, SystemTime};
        let entries = (0..n)
            .map(|i| Entry {
                path: std::path::PathBuf::from(format!("/root/file{i}.md")),
                mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(100 - i as u64),
            })
            .collect();
        App::new_home("/root".into(), entries, cols, rows)
    }

    fn buffer_text(buf: &Buffer) -> String {
        (0..buf.area.height)
            .map(|y| line(buf, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A typed filter keeps the help sheet's corner and name, as the
    /// outline's does: `/fold ───` in place of `┌ carrel — help ───` left
    /// the box open at one corner and unnamed.
    #[test]
    fn a_filtered_help_sheet_keeps_its_corner_and_name() {
        let mut app = App::new("t.md".into(), Document::parse("# T\n\nbody"), 100, 30);
        app.help = Some(crate::app::Help {
            filter: "fold".into(),
            ..Default::default()
        });
        let text = buffer_text(&buffer_of(&app, 100, 30));
        assert!(text.contains("┌ help /fold ─"), "{text}");
        // Too narrow for both: the typed text wins, as in the outline.
        app.help.as_mut().unwrap().filter = "a".repeat(60);
        let text = buffer_text(&buffer_of(&app, 30, 30));
        assert!(text.contains("aaaa") && !text.contains("┌ help"), "{text}");
    }

    /// What is on top is what the keys reach. `update` keeps two panes
    /// from ever being up together, so this state is built by hand — to
    /// pin the painter to `App::pane`, the answer `key_action` routes by.
    /// It used to paint every pane whose field was set, the info card last,
    /// while the keys went to the help sheet: the reported `I`-then-`h`.
    #[test]
    fn the_pane_on_top_is_the_pane_that_owns_the_keys() {
        let mut app = App::new("t.md".into(), Document::parse("# T\n\nbody"), 80, 24);
        app.info = true;
        app.help = Some(crate::app::Help::default());
        assert_eq!(app.pane(), Some(Pane::Help), "help holds the keys");
        let text = buffer_text(&buffer_of(&app, 80, 24));
        assert!(text.contains("carrel — help"), "{text}");
        assert!(
            !text.contains("┌ document"),
            "the info card must not be drawn over (or under) the sheet:\n{text}"
        );
    }

    #[test]
    fn the_reader_paints_the_lamplight_footer() {
        let buf = frame_of("# T\n\nbody text here", 60, 12);
        let foot = line(&buf, 11);
        assert!(foot.starts_with("╭●"), "lamp first: {foot:?}");
        assert!(
            foot.contains("reading") && foot.contains("↑/↓ scroll"),
            "{foot:?}"
        );
        assert!(
            line(&buf, 10).contains("t.md"),
            "status sits above the footer"
        );
    }

    #[test]
    fn the_footer_is_lit_in_lamp_wordmark_and_dim() {
        let buf = frame_of("# T\n\nbody", 60, 12);
        assert_eq!(buf[(1, 11)].style().fg, theme::lamp().fg, "the bulb");
        assert_eq!(buf[(3, 11)].style().fg, theme::wordmark().fg, "the word");
    }

    /// Each hint is a chip: the status bar's surface under key, label and
    /// one cell of padding either side, with a bare cell between chips. That
    /// bare cell is what makes them read as separate buttons rather than as
    /// one long bar, so it is asserted as hard as the surface is.
    #[test]
    fn every_footer_hint_is_a_chip_on_the_status_surface() {
        let buf = frame_of("# T\n\nbody text here", 60, 12);
        let foot = line(&buf, 11);
        let at = foot.find(" ↑/↓ scroll ").expect("the first chip");
        let at = u16::try_from(foot[..at].chars().count()).unwrap();
        let bg = theme::button().bg;
        assert!(bg.is_some(), "a button has a surface");
        for dx in 0..12 {
            assert_eq!(
                buf[(at + dx, 11)].style().bg,
                bg,
                "column {dx} of the chip carries the surface: {foot:?}"
            );
        }
        assert_eq!(
            buf[(at + 1, 11)].style().fg,
            theme::button_key().fg,
            "the key is lit"
        );
        assert_ne!(
            buf[(at - 1, 11)].style().bg,
            bg,
            "the cell before the chip is bare"
        );
        assert_ne!(
            buf[(at + 12, 11)].style().bg,
            bg,
            "the cell between two chips is bare"
        );
        assert_eq!(
            buf[(at + 13, 11)].style().bg,
            bg,
            "and the next chip starts right after it"
        );
        assert!(
            !foot.contains('░') && !foot.contains(" · "),
            "no sentence furniture: {foot:?}"
        );
    }

    /// A hint that names no key is a sentence and must not wear a button's
    /// surface — otherwise the first-run line offers two buttons that do
    /// nothing when clicked.
    #[test]
    fn a_hint_without_a_key_is_a_sentence_not_a_chip() {
        let mut app = App::new("t.md".into(), Document::parse("# T\n\nbody"), 60, 12);
        app.first_run = true;
        let buf = buffer_of(&app, 60, 12);
        let foot = line(&buf, 11);
        assert!(
            foot.contains("click anything · right-click for a menu"),
            "{foot:?}"
        );
        let bg = theme::button().bg;
        for x in 0..60 {
            assert_ne!(buf[(x, 11)].style().bg, bg, "column {x} of {foot:?}");
        }
    }

    #[test]
    fn the_status_row_counts_matches_while_the_needle_is_still_being_typed() {
        let mut app = App::new(
            "t.md".into(),
            Document::parse("# T\n\nneedle and needle and thread"),
            60,
            12,
        );
        crate::app::update(&mut app, Action::SearchOpen(Direction::Forward));
        // Nothing typed is nothing searched: not `no matches`.
        let status = line(&buffer_of(&app, 60, 12), 10);
        assert!(!status.contains("match"), "{status:?}");
        for ch in "needle".chars() {
            crate::app::update(&mut app, Action::SearchKey(SearchKey::Char(ch)));
        }
        let status = line(&buffer_of(&app, 60, 12), 10);
        assert!(status.contains("/needle"), "the needle: {status:?}");
        assert!(
            status.contains("2 matches"),
            "the count answers 'is this finding anything' before Enter, not \
             after: {status:?}"
        );

        // A needle that finds nothing says so rather than falling back to
        // the scroll percentage, which reads as if nothing were happening.
        for ch in "xyz".chars() {
            crate::app::update(&mut app, Action::SearchKey(SearchKey::Char(ch)));
        }
        let status = line(&buffer_of(&app, 60, 12), 10);
        assert!(status.contains("no matches"), "{status:?}");

        // Once a match is accepted the position takes the slot back.
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Backspace));
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Backspace));
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Backspace));
        crate::app::update(&mut app, Action::SearchKey(SearchKey::Accept));
        let status = line(&buffer_of(&app, 60, 12), 10);
        assert!(status.contains("1 of 2"), "{status:?}");
    }

    #[test]
    fn hiding_folds_the_lamp_onto_the_status_row() {
        let mut app = App::new("t.md".into(), Document::parse("# T\n\nbody"), 60, 12);
        crate::app::update(&mut app, Action::HintsToggle);
        let buf = buffer_of(&app, 60, 12);
        let status = line(&buf, 11);
        assert!(status.starts_with("╰○"), "folded lamp: {status:?}");
        assert!(status.contains("t.md"));
        assert!(!buffer_text(&buf).contains("↑/↓ scroll"), "hints are gone");
    }

    #[test]
    fn a_narrow_footer_drops_hints_from_the_right_but_keeps_help() {
        let buf = frame_of("# T\n\nbody", 36, 12);
        let foot = line(&buf, 11);
        assert!(
            foot.contains("h help"),
            "the door to help survives: {foot:?}"
        );
        assert!(
            !foot.contains("outline"),
            "rightmost hints dropped first: {foot:?}"
        );
        assert!(foot.contains("↑/↓ scroll"), "leftmost hints kept: {foot:?}");
    }

    /// A root outside `$HOME` starts with the filesystem root, whose label
    /// is `/`. It is its own separator: `/ tmp / x`, never `/ / tmp / x`.
    #[test]
    fn the_root_segment_is_not_followed_by_a_second_slash() {
        // Only the painted path matters. A long TMPDIR can hide the root
        // behind the breadcrumb's ellipsis before the assertion sees it.
        let app = App::new_home("/library/notes".into(), vec![], 80, 24);
        let buf = buffer_of(&app, 80, 24);
        let row = (0..24)
            .map(|y| line(&buf, y))
            .find(|row| row.contains("notes"))
            .expect("the path row");
        assert!(!row.contains("/ /"), "doubled root: {row:?}");
        assert!(
            row.contains("/ library / notes"),
            "root then one separator: {row:?}"
        );
    }

    #[test]
    fn the_home_footer_replaces_the_old_hints_row() {
        let buf = buffer_of(&home_app(3, 60, 16), 60, 16);
        let foot = line(&buf, 15);
        assert!(
            foot.starts_with("╭●") && foot.contains("browse"),
            "{foot:?}"
        );
        assert!(foot.contains("d folder"), "{foot:?}");
    }

    #[test]
    fn the_search_footer_swaps_and_never_promises_n_before_accept() {
        let mut app = App::new("t.md".into(), Document::parse("# T\n\nneedle"), 60, 12);
        crate::app::update(&mut app, Action::SearchOpen(Direction::Forward));
        let buf = buffer_of(&app, 60, 12);
        let foot = line(&buf, 11);
        assert!(
            foot.contains("searching") && foot.contains("enter jump"),
            "{foot:?}"
        );
        assert!(
            !foot.contains("n/N"),
            "n/N is not live while typing: {foot:?}"
        );
    }

    #[test]
    fn the_home_screen_shows_the_lamplight_splash_when_there_is_room() {
        let buf = buffer_of(&home_app(3, 80, 24), 80, 24);
        assert!(line(&buf, 0).contains('●'), "lamp: {:?}", line(&buf, 0));
        assert!(
            line(&buf, 2).contains("carrel") && line(&buf, 2).contains('░'),
            "the word sits lit in the pool: {:?}",
            line(&buf, 2)
        );
        assert!(
            line(&buf, 4).contains('┷') && line(&buf, 4).contains('━'),
            "the desk under the lamp: {:?}",
            line(&buf, 4)
        );
        assert!(
            line(&buf, 5).contains("quiet place"),
            "row 5: {:?}",
            line(&buf, 5)
        );
    }

    #[test]
    fn the_splash_is_lit_in_the_lamp_and_wordmark_styles() {
        let buf = buffer_of(&home_app(3, 80, 24), 80, 24);
        // Art starts at x = 1: `╭──●` puts the bulb at x = 4; row 2 is
        // `│ ░░░░  carrel  ░░░` — pool from x = 3, the word's `c` at x = 9.
        assert_eq!(buf[(4, 0)].style().fg, theme::lamp().fg, "the bulb");
        assert_eq!(buf[(3, 2)].style().fg, theme::lamp().fg, "the pool");
        assert_eq!(buf[(9, 2)].style().fg, theme::wordmark().fg, "the word");
        assert_eq!(buf[(1, 1)].style().fg, theme::dim().fg, "the wall");
        assert_eq!(buf[(1, 4)].style().fg, theme::dim().fg, "the desk is wood");
    }

    #[test]
    fn a_small_terminal_collapses_the_wordmark_to_one_line() {
        let buf = buffer_of(&home_app(3, 20, 10), 20, 10);
        assert!(line(&buf, 0).contains("carrel"), "{:?}", line(&buf, 0));
        assert!(
            !line(&buf, 0).contains('░') && !line(&buf, 0).contains('●'),
            "must not paint art it cannot fit"
        );
    }

    #[test]
    fn the_splash_never_exceeds_its_measured_width() {
        assert_eq!(
            carrel_core::display_width(SPLASH_POOL) + 2,
            SPLASH_W,
            "wall + pool is the splash's full width"
        );
        assert_eq!(
            carrel_core::display_width(SPLASH_DESK),
            SPLASH_W,
            "the desk spans exactly the splash width"
        );
    }

    #[test]
    fn an_empty_root_says_so_and_points_at_the_picker() {
        let mut app = home_app(0, 60, 16);
        if let Screen::Home(h) = &mut app.screen {
            h.finish_scan(0);
        }
        let buf = buffer_of(&app, 60, 16);
        let all: String = (0..16)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("Nothing to read here"), "{all}");
        assert!(
            all.contains("[ choose a folder ]"),
            "with a button that opens the picker:\n{all}"
        );
    }

    #[test]
    fn a_starved_filter_offers_to_clear_itself() {
        let mut app = home_app(2, 60, 16);
        if let Screen::Home(h) = &mut app.screen {
            // The fixture's entries never come from a real walk, so ending
            // the scan would drop them as stale; still it instead.
            h.scanning = false;
            h.filter = "zzz-no-such-file".into();
            h.refilter();
        }
        let buf = buffer_of(&app, 60, 16);
        let all: String = (0..16)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("No file matches that filter"), "{all}");
        assert!(
            all.contains("[ clear ]"),
            "with a button that clears it:\n{all}"
        );
    }

    #[test]
    fn the_focused_code_block_carries_a_copy_button() {
        let src = "intro\n\n```rust\nfn main() {}\n```\n";
        let mut app = App::new("t.md".into(), Document::parse(src), 40, 10);
        crate::app::update(&mut app, Action::CodeStep(1));
        let buf = buffer_of(&app, 40, 10);
        let all: String = (0..10).map(|y| line(&buf, y) + "\n").collect();
        assert!(all.contains("[copy]"), "the chip follows the focus:\n{all}");

        // Unfocused blocks carry none: the button is one, where you are.
        let plain = buffer_of(
            &App::new("t.md".into(), Document::parse(src), 40, 10),
            40,
            10,
        );
        let none: String = (0..10).map(|y| line(&plain, y) + "\n").collect();
        assert!(!none.contains("[copy]"), "no focus, no chip:\n{none}");
    }

    #[test]
    fn exactly_one_row_is_marked_selected() {
        let buf = buffer_of(&home_app(4, 60, 16), 60, 16);
        let marked = (0..16).filter(|y| line(&buf, *y).starts_with('▸')).count();
        assert_eq!(marked, 1);
    }

    #[test]
    fn a_live_scan_shows_an_indicator() {
        let buf = buffer_of(&home_app(2, 60, 16), 60, 16);
        let all: String = (0..16)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("scanning"), "{all}");
    }

    #[test]
    fn the_picker_overlays_the_list() {
        let mut app = home_app(4, 60, 20);
        crate::app::update(&mut app, Action::PickerOpen);
        // The dialog opens ready to filter, so typing `/` path-completes
        // from the filesystem root — `/` being one directory every
        // machine has — without depending on the fixture's root.
        crate::app::update(&mut app, Action::HomeKey(SearchKey::Char('/')));
        let buf = buffer_of(&app, 60, 20);
        let all: String = (0..20)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("choose a folder"), "{all}");
        // The input row echoes what is being typed, with a cursor after it.
        assert!(all.contains("› /▏"), "no input row:\n{all}");
        // …and the matches for it are listed beneath, `/` being one
        // directory every machine has.
        assert!(all.contains("▸"), "no highlight:\n{all}");
        assert!(all.contains("/bin"), "no match list:\n{all}");
        // …with the dialog's own buttons along the bottom and a way out
        // in the corner, so a mouse never has to find the footer.
        assert!(all.contains("[ open ⏎ ]"), "no open button:\n{all}");
        assert!(all.contains("[ cancel ]"), "no cancel button:\n{all}");
        assert!(all.contains("✕"), "no corner close:\n{all}");
    }

    #[test]
    fn the_picker_marks_where_you_are_and_where_you_can_go() {
        let d = tempfile::tempdir().unwrap();
        let root = d
            .path()
            .join("a-long-parent-directory-that-will-fill-the-path-column")
            .join("library");
        std::fs::create_dir_all(root.join("live")).unwrap();
        let mut app = App::new_home(root, vec![], 60, 20);
        crate::app::update(&mut app, Action::PickerOpen);
        let buf = buffer_of(&app, 60, 20);
        let all: String = (0..20)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains(".."), "the way up:\n{all}");
        assert!(all.contains("· here"), "the orientation anchor:\n{all}");
        assert!(all.contains("live"), "the children:\n{all}");
    }

    #[test]
    fn a_wrapped_code_line_is_marked_under_its_own_indentation() {
        let src = "```rust\nfn main() {\n    let result = compute(alpha, beta);\n}\n```\n";
        let buf = frame_of(src, 30, 12);
        let all: String = (0..9)
            .map(|y| text_line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains('↳'), "no continuation marker:\n{all}");
        // The marker sits at the code line's own indent, column 4.
        let marked = (0..9)
            .map(|y| text_line(&buf, y))
            .find(|l| l.contains('↳'))
            .unwrap();
        assert!(marked.starts_with("    ↳ "), "marker column: {marked:?}");
    }

    #[test]
    fn wrapped_prose_gets_no_marker() {
        let buf = frame_of("alpha beta gamma delta epsilon zeta eta\n", 14, 10);
        let all: String = (0..10)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!all.contains('↳'), "prose must not be marked:\n{all}");
    }

    #[test]
    fn visible_links_are_collected_for_the_osc8_pass() {
        let app = App::new(
            "t.md".into(),
            Document::parse("see [docs](https://example.com/d) here"),
            40,
            6,
        );
        let mut t = Terminal::new(TestBackend::new(40, 6)).unwrap();
        let mut links = Vec::new();
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        assert_eq!(links.len(), 1, "{links:?}");
        assert_eq!(links[0].text, "docs");
        assert_eq!(links[0].url, "https://example.com/d");
    }

    #[test]
    fn the_selected_link_is_highlighted_and_still_a_hyperlink() {
        let mut app = App::new(
            "t.md".into(),
            Document::parse("see [docs](https://example.com/d) here"),
            40,
            6,
        );
        crate::app::update(&mut app, Action::LinkStep(1));
        let mut t = Terminal::new(TestBackend::new(40, 6)).unwrap();
        let mut links = Vec::new();
        t.draw(|f| draw_with_links(f, &app, &mut links)).unwrap();
        // It was left out of the hyperlink pass while that pass repainted
        // every span in one fixed colour and would have wiped the
        // highlight. The pass repaints what the cell holds now, so the link
        // `Tab` is on is as much a link to the terminal as any other.
        assert_eq!(links.len(), 1, "{links:?}");
        assert_eq!(links[0].url, "https://example.com/d");
        assert_eq!(links[0].text, "docs");
        assert_eq!(links[0].style.bg, theme::link_selected().bg);
        let buf = t.backend().buffer().clone();
        assert_eq!(
            tcell(&buf, 4, 0).style().bg,
            theme::link_selected().bg,
            "{:?}",
            text_line(&buf, 0)
        );
        // And the URL is in the status bar for copying.
        assert!(line(&buf, 5).contains("example.com"), "{:?}", line(&buf, 5));
    }

    #[test]
    fn a_ready_image_paints_halfblock_cells_with_its_colour() {
        use ratatui_image::FontSize;
        use ratatui_image::picker::Picker;

        let mut app = App::new(
            "t.md".into(),
            Document::parse("![alt](p.png)\n\nprose after\n"),
            30,
            10,
        );
        // Pixels "arrived": a solid red 40×32 image at an 8×16 font.
        let img_block = carrel_core::BlockIdx(0);
        app.image_dims.insert(img_block, (40, 32));
        app.relayout();
        assert_eq!(
            app.layout.content_height(&app.doc, img_block),
            2,
            "32 px / 16 px per row",
        );

        // Deprecated in favour of the stdio-query constructor, which leaks an
        // input-stealing thread on timeout — the same reason main.rs avoids it.
        #[allow(deprecated)]
        let picker = Picker::from_fontsize(FontSize::new(8, 16));
        let red = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            40,
            32,
            image::Rgb([200, 30, 30]),
        ));
        let mut protocols = HashMap::from([(img_block, picker.new_resize_protocol(red))]);

        let mut t = Terminal::new(TestBackend::new(30, 10)).unwrap();
        t.draw(|f| draw_full(f, &app, &mut Painted::default(), &mut protocols))
            .unwrap();
        let buf = t.backend().buffer().clone();

        // Half-blocks carry the image colour in fg and/or bg of ▀ cells.
        let cell = tcell(&buf, 0, 0);
        let reddish = |c: Option<ratatui::style::Color>| matches!(c, Some(ratatui::style::Color::Rgb(r, g, b)) if r > 150 && g < 90 && b < 90);
        assert!(
            reddish(cell.style().fg) || reddish(cell.style().bg),
            "expected the image's red in cell (0,0): {cell:?}",
        );
        // The alt text is NOT painted for a ready image.
        assert!(
            !text_line(&buf, 0).contains("alt"),
            "{:?}",
            text_line(&buf, 0)
        );
        // Prose after the image still renders.
        let all: String = (0..10)
            .map(|y| line(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("prose after"), "{all}");
    }

    #[test]
    fn a_loading_or_remote_image_renders_dim_alt_text() {
        let buf = frame_of("![the alt text](https://example.com/x.png)\n", 40, 6);
        assert!(
            text_line(&buf, 0).contains("the alt text"),
            "{:?}",
            text_line(&buf, 0)
        );
        assert_eq!(
            tcell(&buf, 0, 0).style().fg,
            theme::dim().fg,
            "alt text is dim"
        );
    }

    #[test]
    fn at_the_bottom_the_app_says_it_is_at_the_bottom() {
        // The original report was "can't scroll to the bottom" — the motion
        // was fine, but the percent read 84% and the thumb stopped short, so
        // the reader was being told they weren't there. Both must agree now.
        let mut src = String::new();
        for i in 1..=30 {
            use std::fmt::Write as _;
            let _ = write!(src, "para {i}\n\n");
        }
        let mut app = App::new("t.md".into(), Document::parse(&src), 30, 10);
        crate::app::update(&mut app, Action::GoToEnd);

        let mut t = Terminal::new(TestBackend::new(30, 10)).unwrap();
        t.draw(|f| draw(f, &app)).unwrap();
        let buf = t.backend().buffer().clone();

        assert!(
            line(&buf, 8).contains("100%"),
            "status: {:?}",
            line(&buf, 8)
        );
        // The thumb's bottom cell is the bar's bottom cell. The bar keeps
        // the true right edge and its track aligns with the text rows.
        let bar_x = 30 - 1;
        let th = App::text_size(30, 10, true, app.band(), crate::config::DEFAULT_MEASURE, 0).2;
        let (top_y, bottom_y) = (app.text_y(), app.text_y() + th - 1);
        assert_eq!(
            buf[(bar_x, bottom_y)].symbol(),
            "█",
            "thumb touches the bottom"
        );
        assert_eq!(buf[(bar_x, top_y)].symbol(), "│", "and has left the top");
    }

    #[test]
    fn a_rust_keyword_is_painted_with_the_keyword_style() {
        let buf = frame_of("```rust\nfn main() {}\n```\n\nprose\n", 30, 8);
        // Row 0 starts with "fn" — the keyword's own colour, not code-plain.
        assert_eq!(
            tcell(&buf, 0, 0).style().fg,
            theme::token(carrel_core::TokenKind::Keyword).fg,
            "keyword cell: {:?}",
            text_line(&buf, 0),
        );
        // The prose row keeps the terminal's own foreground.
        let prose_y = (0..5)
            .find(|y| text_line(&buf, *y).starts_with("prose"))
            .unwrap();
        assert_eq!(
            tcell(&buf, 0, prose_y).style().fg,
            Some(ratatui::style::Color::Reset),
            "prose must not inherit code styling",
        );
    }

    #[test]
    fn a_heading_is_styled_and_body_text_is_not() {
        let buf = frame_of("# Title\n\nbody\n", 20, 6);
        assert_eq!(
            tcell(&buf, 0, 0).style().fg,
            theme::heading(1).fg,
            "heading coloured"
        );
        // A cell spells "inherit the terminal" as `Color::Reset`, where a
        // `Style` spells it `None`. Both mean the palette stayed off body text.
        assert_eq!(
            tcell(&buf, 0, 1).style().fg,
            Some(ratatui::style::Color::Reset),
            "body inherits the terminal",
        );
    }

    const WIDE_MD: &str = "\
| name | city |\n|---|---|\n\
| alpha person with a long value | lisbon |\n\
| beta | kuala lumpur |\n";

    #[test]
    fn a_wide_table_paints_cards_with_labels_rules_and_a_bold_legend() {
        let buf = frame_of(WIDE_MD, 28, 16);
        let all: Vec<String> = (0..13).map(|y| text_line(&buf, y)).collect();
        // Legend first, then a rule, then labelled values.
        assert!(all[0].starts_with("name"), "legend: {:?}", all[0]);
        assert!(all.iter().any(|l| l.starts_with('─')), "rules: {all:?}");
        assert!(
            all.iter()
                .any(|l| l.starts_with("name") && l.contains("alpha")),
            "gutter label beside value: {all:?}"
        );
        assert!(
            all.iter()
                .any(|l| l.starts_with("city") && l.contains("lisbon")),
            "{all:?}"
        );
        // The legend is bold; gutter labels are not part of the text (dim).
        assert!(
            tcell(&buf, 0, 0)
                .style()
                .add_modifier
                .contains(Modifier::BOLD)
        );
    }

    #[test]
    fn a_fitting_table_still_paints_aligned_columns_with_separators() {
        let buf = frame_of("| a | b |\n|---|---|\n| c | d |\n", 40, 6);
        assert!(text_line(&buf, 0).contains('│'), "{:?}", text_line(&buf, 0));
    }

    #[test]
    fn card_value_continuation_rows_hang_under_the_value_column() {
        let buf = frame_of(WIDE_MD, 28, 16);
        let label_row = (0..13)
            .find(|&y| {
                text_line(&buf, y).starts_with("name") && text_line(&buf, y).contains("alpha")
            })
            .unwrap();
        let cont = text_line(&buf, label_row + 1);
        assert!(
            cont.starts_with(' ') && !cont.trim().is_empty(),
            "wrapped value continues under the value column: {cont:?}"
        );
    }
}

/// The panes' own frames: where they sit, and what their borders offer.
#[cfg(test)]
mod pane_frame_tests {
    use super::*;
    use crate::app::update;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    fn paint(app: &App) -> (Buffer, Painted) {
        let mut painted = Painted::default();
        let mut t = Terminal::new(TestBackend::new(app.cols, app.rows)).unwrap();
        t.draw(|f| draw_full(f, app, &mut painted, &mut HashMap::new()))
            .unwrap();
        (t.backend().buffer().clone(), painted)
    }

    fn backlinks_pane(rows: usize, capped: bool) -> App {
        let mut a = App::new("t.md".into(), carrel_core::Document::parse("# T\n"), 80, 16);
        a.backlinks = Some(crate::app::Backlinks {
            rows: (0..rows)
                .map(|i| crate::links::Backlink {
                    path: format!("/lib/docs/guide/chapter-{i:03}.md").into(),
                    line: "a long line of context around [the target](../../docs/guide/target.md) \
                           and the target again, well past the width of the pane"
                        .into(),
                })
                .collect(),
            selected: 0,
            done: true,
            root: Some("/lib".into()),
            capped,
        });
        a
    }

    fn screen(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect()
    }

    /// The file is the answer, so it is what a row keeps: with more hits
    /// than rows each one is a single line, and that line used to be the
    /// END of `path · context` — the same context thirty times, no name.
    #[test]
    fn every_backlinks_row_names_its_file_however_little_room_there_is() {
        let (buf, _) = paint(&backlinks_pane(40, false));
        let rows = screen(&buf);
        let listed: Vec<&String> = rows.iter().filter(|r| r.contains("chapter-")).collect();
        assert!(listed.len() >= 6, "{rows:#?}");
        for (i, row) in listed.iter().enumerate() {
            assert!(
                row.contains(&format!("docs/guide/chapter-{i:03}.md")),
                "row {i} lost its file: {row:?}"
            );
        }
        // And each still shows as much of its line as fits after the name.
        assert!(
            listed[3].contains("· a long line of context"),
            "{:?}",
            listed[3]
        );
        // A name too long for the row is cut from the front, as a path is.
        let mut a = backlinks_pane(40, false);
        for (i, row) in a.backlinks.as_mut().unwrap().rows.iter_mut().enumerate() {
            row.path = format!("/lib/{}/chapter-{i:03}.md", "deep/".repeat(30)).into();
        }
        let (buf, _) = paint(&a);
        let rows = screen(&buf);
        assert!(
            rows.iter().any(|r| r.contains("chapter-003.md")),
            "{rows:#?}"
        );
    }

    /// `200 found` read as "there are 200" when the search had stopped at
    /// its cap with more files unread.
    #[test]
    fn a_capped_backlinks_search_says_it_shows_the_first() {
        let lead = |app: &App| {
            let (buf, _) = paint(app);
            screen(&buf)
                .into_iter()
                .find(|r| r.contains(" found"))
                .unwrap_or_default()
        };
        assert!(lead(&backlinks_pane(200, true)).contains("first 200 found"));
        let whole = lead(&backlinks_pane(200, false));
        assert!(
            whole.contains("200 found") && !whole.contains("first"),
            "{whole:?}"
        );
    }

    /// A menu opened over CJK text whose left edge lands on the right half
    /// of a character: the character must not survive into the border's
    /// column, or the terminal draws it over the `│` (and ratatui's diff,
    /// seeing the character unchanged, never sends the border at all).
    #[test]
    fn an_overlay_edge_never_sits_inside_a_wide_character() {
        let src = "文".repeat(200);
        let mut bad = Vec::new();
        for x in 3..14 {
            let mut a = App::new("t.md".into(), carrel_core::Document::parse(&src), 40, 16);
            update(
                &mut a,
                Action::MenuOpen {
                    at: (x, 3),
                    byte: Some(0),
                },
            );
            let (buf, painted) = paint(&a);
            let Some(z) = painted
                .targets
                .as_slice()
                .iter()
                .find(|t| t.z == Z_MENU && t.action == Action::Absorb)
                .map(|t| t.zone)
            else {
                panic!("no menu at {x}");
            };
            for y in z.y..z.y + z.h {
                let left = buf[(z.x - 1, y)].symbol();
                if display_width(left) > 1 {
                    bad.push(format!("menu at x={}: {left:?} at row {y}", z.x));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// The same for the reader's panes, which are centred: across a run of
    /// widths their left edge falls on both halves of a CJK character.
    #[test]
    fn a_pane_edge_never_sits_inside_a_wide_character() {
        let src = "文".repeat(400);
        let mut bad = Vec::new();
        let mut cut = 0;
        for open in [Action::HelpToggle, Action::InfoToggle] {
            for cols in (40..60).chain(100..120) {
                let mut a = App::new("t.md".into(), carrel_core::Document::parse(&src), cols, 20);
                update(&mut a, open);
                let (buf, painted) = paint(&a);
                for z in painted
                    .targets
                    .as_slice()
                    .iter()
                    .filter(|t| t.z >= Z_OVERLAY && t.action == Action::Absorb && t.zone.x > 0)
                    .map(|t| t.zone)
                {
                    for y in z.y..z.y + z.h {
                        let left = buf[(z.x - 1, y)].symbol();
                        cut += usize::from(left == " ");
                        if display_width(left) > 1 {
                            bad.push(format!(
                                "{open:?} at {cols}: {left:?} at ({}, {y})",
                                z.x - 1
                            ));
                        }
                    }
                }
            }
        }
        assert!(cut > 0, "some edge fell beside the text: {bad:#?}");
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn row_text(buf: &Buffer, y: u16, from: u16, to: u16) -> Vec<(u16, String)> {
        (from..to)
            .map(|x| (x, buf[(x, y)].symbol().to_string()))
            .collect()
    }

    /// The panes drawn as a card: a rectangle with a border, inside the
    /// frame. The lightbox and the notes pane own the whole frame, the
    /// menu is a popup with its own rule, and the search prompt IS the
    /// status row.
    pub(super) const fn is_card(p: Pane) -> bool {
        !matches!(p, Pane::Lightbox | Pane::Notes | Pane::Menu | Pane::Search)
    }

    /// The card's rectangle, read off the PAINT rather than the targets —
    /// so a pane that registered more than it drew cannot pass by
    /// defining its own extent. Top and right edge from its `×`, bottom
    /// and left edge from the `└` its foot starts with. The folder dialog
    /// has no `└`; its geometry is `Home::picker_view`, the one derivation.
    pub(super) fn card_of(app: &App, buf: &Buffer, painted: &Painted) -> Option<Rect> {
        if let Some(h) = app
            .home()
            .filter(|h| h.mode == crate::home::HomeMode::Picker)
        {
            let ((x, y, w, hh), _, _) = h.picker_view(app.cols, app.pane_rows());
            return Some(Rect::new(x, y, w, hh));
        }
        let close = painted
            .targets
            .as_slice()
            .iter()
            .filter(|t| t.zone.w == 3 && t.zone.h == 1 && t.z == Z_OVERLAY)
            .find(|t| buf[(t.zone.x + 1, t.zone.y)].symbol() == "×")?;
        let (top, right) = (close.zone.y, close.zone.x + 3);
        let (left, bottom) = (top + 1..app.rows).find_map(|y| {
            (0..right)
                .find(|&x| buf[(x, y)].symbol() == "└")
                .map(|x| (x, y))
        })?;
        Some(Rect::new(left, top, right - left, bottom - top + 1))
    }

    fn sizes() -> Vec<(u16, u16, bool)> {
        let mut v = Vec::new();
        for cols in [12, 20, 34, 40, 59, 60, 80, 100, 200] {
            for rows in [3, 4, 5, 6, 7, 8, 9, 12, 14, 15, 16, 17, 18, 20, 24, 40] {
                for hints in [true, false] {
                    v.push((cols, rows, hints));
                }
            }
        }
        v
    }

    /// **A pane never covers the status row or the footer.** Those rows
    /// carry `≡` and the lamp, which stay live while a pane is up. Help
    /// at 80×24 used to put its bottom border ON the status row (leaving
    /// `⌂ README.m└ type to filter … ───eme · q quit ≡`), and at 60×14 help
    /// and the outline covered the whole screen, `≡` and lamp included.
    ///
    /// At every size where the pane is drawn, `≡` is painted and answers a
    /// click with the menu, the lamp (when the footer shows) answers with
    /// itself, and no pane surface reaches either row. Where the pane
    /// cannot fit, the documented exception holds instead: the "needs
    /// room" card owns the frame and offers its own way out.
    #[test]
    fn no_pane_covers_the_status_row_or_the_footer_at_any_size() {
        let mut problems = Vec::new();
        for (cols, rows, hints) in sizes() {
            for (pane, face, mut app) in crate::footer::tests::every_pane_face() {
                if !is_card(pane) {
                    continue;
                }
                app.hints = hints;
                app.on_resize(cols, rows);
                let face = format!("{face} at {cols}x{rows} hints={hints}");
                let (buf, painted) = paint(&app);
                if let Some((name, _)) = app.blocked_pane() {
                    let top: String = row_text(&buf, 0, 0, cols)
                        .into_iter()
                        .map(|(_, s)| s)
                        .collect();
                    if !top.starts_with(&name[..name.len().min(usize::from(cols))]) {
                        problems.push(format!("{face}: blocked, but no card: {top:?}"));
                    }
                    continue;
                }
                let footer = App::show_hints(rows, hints);
                let status_y = rows - 1 - u16::from(footer);
                if app.pane_rows() == rows {
                    // The documented exception: a pane that cannot show
                    // its choices above the chrome takes the frame rather
                    // than give them up — only ever in a short window.
                    if status_y >= 6 {
                        problems.push(format!("{face}: took the chrome rows"));
                    }
                    continue;
                }
                let launcher = (cols - 1, status_y);
                if buf[launcher].symbol() != "≡" {
                    problems.push(format!("{face}: no ≡ at {launcher:?}"));
                }
                match painted
                    .targets
                    .hit(launcher.0, launcher.1)
                    .map(|h| h.action)
                {
                    Some(Action::MenuOpen { .. }) => {}
                    other => problems.push(format!("{face}: ≡ answers {other:?}")),
                }
                if footer {
                    match painted.targets.hit(0, rows - 1).map(|h| h.action) {
                        Some(Action::HintsToggle) => {}
                        other => problems.push(format!("{face}: the lamp answers {other:?}")),
                    }
                }
                for t in painted.targets.as_slice() {
                    if t.action == Action::Absorb
                        && t.z >= Z_OVERLAY
                        && t.zone.y + t.zone.h > status_y
                    {
                        problems.push(format!("{face}: the pane reaches row {status_y}"));
                    }
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} problems:\n{}",
            problems.len(),
            problems[..problems.len().min(40)].join("\n")
        );
    }

    /// **What `menu::reach` says about the list panes' cursors is true.**
    /// It classes the marks, backlinks and forward panes' move (both
    /// directions) and open actions as `Chrome` — painted buttons — and the
    /// outline's move as keyboard-only. Each pane is painted and its frame's
    /// registered targets read back: the three must carry all three
    /// buttons, and the outline must carry none for its cursor.
    #[test]
    fn the_list_panes_cursor_buttons_are_what_reach_says() {
        use crate::app::Pane;
        let mut checked = 0;
        for (pane, face, mut app) in crate::footer::tests::every_pane_face() {
            let want: &[Action] = match pane {
                Pane::Marks => &[
                    Action::MarkListMove(1),
                    Action::MarkListMove(-1),
                    Action::MarkListJump,
                ],
                Pane::Backlinks => &[
                    Action::BacklinksMove(1),
                    Action::BacklinksMove(-1),
                    Action::BacklinksOpen,
                ],
                Pane::Forward => &[
                    Action::ForwardMove(1),
                    Action::ForwardMove(-1),
                    Action::ForwardOpen,
                ],
                Pane::Outline => &[],
                _ => continue,
            };
            app.on_resize(80, 24);
            let (_, painted) = paint(&app);
            let got: Vec<Action> = painted
                .targets
                .as_slice()
                .iter()
                .map(|t| t.action)
                .collect();
            for a in want {
                assert!(got.contains(a), "{face}: no button sends {a:?}");
            }
            if pane == Pane::Outline {
                assert!(
                    !got.iter().any(|a| matches!(a, Action::OutlineMove(_))),
                    "{face}: the outline's cursor has a button now; reclassify it"
                );
            }
            checked += 1;
        }
        assert!(checked >= 4, "the faces were walked, checked {checked}");
    }

    /// **Every key a pane's frame names is a button that does what the key
    /// does.** The info card's border said `I close` and a click on it did
    /// nothing; the other borders said `↵ jump`, `esc close` and `↑↓
    /// scroll` as text. Each key token on a card's top or bottom row (and
    /// on the notes pane's title and foot) must be covered by a target,
    /// and that target must be the action the pane's own hint table gives
    /// that key — the table the honesty test presses through the real
    /// dispatcher. A key painted with no button, or a button doing
    /// something else, fails.
    #[test]
    fn every_key_named_on_a_pane_frame_is_a_button_for_it() {
        let mut problems = Vec::new();
        let mut checked = 0;
        for (cols, rows) in [(60, 20), (80, 24), (100, 40), (40, 12), (34, 9)] {
            for (pane, face, mut app) in crate::footer::tests::every_pane_face() {
                if matches!(pane, Pane::Menu | Pane::Search | Pane::Lightbox) {
                    continue;
                }
                app.on_resize(cols, rows);
                let face = format!("{face} at {cols}x{rows}");
                if app.blocked_pane().is_some() {
                    continue;
                }
                let (buf, painted) = paint(&app);
                // Key → the action its button must perform.
                let mut want: HashMap<String, Action> = HashMap::new();
                for h in crate::footer::of(&app).hints {
                    let Some(a) = h.click else { continue };
                    if h.key == "↑/↓" {
                        want.insert("↑".into(), crate::keymap::upward(a).unwrap());
                        want.insert("↓".into(), a);
                    } else {
                        want.insert(h.key.into(), a);
                    }
                    if h.key == "enter" {
                        want.insert("⏎".into(), a);
                    }
                }
                let (area, lines) = if pane == Pane::Notes {
                    let full = Rect::new(0, 0, cols, rows);
                    let a = if cols >= 30 && rows >= 8 {
                        Rect::new(2, 1, cols - 4, rows - 2)
                    } else {
                        full
                    };
                    // The draft's foot names `Ctrl-J`, which inserts a line.
                    want.insert(
                        "Ctrl-J".into(),
                        Action::NoteInput(crate::action::NoteKey::Newline),
                    );
                    (a, vec![a.y, a.bottom() - 1])
                } else {
                    let Some(card) = card_of(&app, &buf, &painted) else {
                        problems.push(format!("{face}: no card found"));
                        continue;
                    };
                    (card, vec![card.y, card.bottom() - 1])
                };
                // Every way a key has been spelled on a frame, so an old
                // spelling coming back without a button is caught too.
                let keys: Vec<String> = want
                    .keys()
                    .cloned()
                    .chain(
                        ["↵", "I", "Esc", "Enter", "esc", "enter", "↑", "↓", "Ctrl-J"]
                            .map(String::from),
                    )
                    .collect();
                for y in lines {
                    let cells = row_text(&buf, y, area.x, area.right());
                    // Tokens: runs of cells between spaces, rules and dots.
                    let mut tokens: Vec<(u16, String)> = Vec::new();
                    let mut cur: Option<(u16, String)> = None;
                    for (x, s) in cells {
                        let sep = s == " " || s == "─" || s == "·" || s == "/" || s.is_empty();
                        if sep {
                            tokens.extend(cur.take());
                        } else {
                            cur.get_or_insert((x, String::new())).1.push_str(&s);
                        }
                    }
                    tokens.extend(cur.take());
                    for (x, tok) in tokens {
                        let tok = tok.trim_matches(['[', ']', '└', '┌']).to_string();
                        if !keys.contains(&tok) {
                            continue;
                        }
                        checked += 1;
                        let hit = painted.targets.hit(x, y).map(|h| h.action);
                        let expected = want.get(&tok).copied();
                        if expected.is_none() || hit != expected {
                            problems.push(format!(
                                "{face}: `{tok}` at ({x},{y}) answers {hit:?}, its key does {expected:?}"
                            ));
                        }
                    }
                }
            }
        }
        assert!(checked > 50, "the frames must be walked, got {checked}");
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// **The margin outline never cuts a heading silently.** It clipped
    /// at the gutter's cell budget, so "Reading what an agent just wrote"
    /// read "Reading what an ag" at any width, while the popup outline
    /// says `…`. Every margin row is the whole heading or ends in `…`.
    #[test]
    fn the_margin_outline_cuts_with_an_ellipsis() {
        let src = "# Carrel\n\nbody\n\n## Reading what an agent just wrote\n\nbody\n\n\
                   ### Diffs, and the pager that git starts for you\n\nbody\n";
        let labels = [
            "Carrel",
            "Reading what an agent just wrote",
            "Diffs, and the pager that git starts for you",
        ];
        let mut seen = 0;
        for cols in [140, 160, 200] {
            let mut app = App::new("t.md".into(), carrel_core::Document::parse(src), cols, 20);
            app.outline_margin = true;
            app.on_resize(cols, 20);
            let g = app.gutter_w();
            assert!(g > 0, "no gutter at {cols}");
            let (buf, _) = paint(&app);
            for y in 0..20 {
                let row: String = (crate::app::PAD_LEFT + 1..crate::app::PAD_LEFT + g - 1)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect();
                let row = row.trim();
                let Some(first) = row.chars().next() else {
                    continue;
                };
                if !labels.iter().any(|l| l.starts_with(first)) {
                    continue;
                }
                seen += 1;
                assert!(
                    labels.contains(&row) || row.ends_with('…'),
                    "{cols} columns: margin row {row:?} is cut without an ellipsis"
                );
            }
        }
        assert!(seen >= 6, "the margin rows must be read, saw {seen}");
    }

    /// **A filtering pane's input row holds still while its matches
    /// change** — the home folder dialog's rule. The outline was centred
    /// by its match count, so typing `inst` moved its title from row 2 to
    /// row 10 under the reader's eyes.
    #[test]
    fn a_filtering_pane_keeps_its_title_row_while_matches_change() {
        use std::fmt::Write as _;
        let mut src = String::new();
        for i in 0..30 {
            let _ = write!(src, "# Heading {i}\n\nbody\n\n");
        }
        src.push_str("# Install\n\nbody\n");
        for (cols, rows) in [(100, 40), (80, 24), (60, 20)] {
            for opener in [Action::OutlineToggle, Action::HelpToggle] {
                let mut app = App::new(
                    "t.md".into(),
                    carrel_core::Document::parse(&src),
                    cols,
                    rows,
                );
                update(&mut app, opener);
                let title_y = |app: &App| {
                    let (buf, painted) = paint(app);
                    card_of(app, &buf, &painted).map(|c| c.y)
                };
                let before = title_y(&app);
                assert!(before.is_some(), "{opener:?} at {cols}x{rows}: no card");
                for c in "inst".chars() {
                    let key = if opener == Action::OutlineToggle {
                        Action::OutlineKey(crate::action::SearchKey::Char(c))
                    } else {
                        Action::HelpKey(crate::action::SearchKey::Char(c))
                    };
                    update(&mut app, key);
                    assert_eq!(
                        title_y(&app),
                        before,
                        "{opener:?} at {cols}x{rows}: the title moved typing {c:?}"
                    );
                }
            }
        }
    }

    /// A label's cut last row goes on from where its rows stopped — inside
    /// a token, too, with no space invented where a row cut it.
    #[test]
    fn the_rest_of_a_label_resumes_where_its_rows_stopped() {
        let rows = vec!["see the".to_string(), "path /usr/sh".to_string()];
        assert_eq!(
            rest_of("see  the path /usr/share/doc\nand more", &rows),
            "are/doc and more"
        );
        assert_eq!(rest_of("short", &["short".to_string()]), "");
    }

    /// **The defect** (black-box review, 2026-10-31): at 12–20 rows a long
    /// footnote's box was sized against the whole window and, fitting
    /// neither below its mark nor above, was pinned to row 0 — over the
    /// mark it explains and over the status and hint rows. The box keeps to
    /// the page, above the footer, on one side of its mark, and is still
    /// drawn wherever that leaves it room to say anything.
    #[test]
    fn a_footnote_box_never_covers_its_mark_or_the_footer() {
        let note = (0..40)
            .map(|i| format!("note line {i}"))
            .collect::<Vec<_>>()
            .join("\n\n    ");
        let filler = "Filler.\n\n".repeat(30);
        for short in [false, true] {
            let body = if short {
                "a short note".to_string()
            } else {
                note.clone()
            };
            let src = format!("# Head\n\nBody[^n] text.\n\n{filler}[^n]: {body}\n");
            for rows in 12..=20u16 {
                let base = App::new("t.md".into(), carrel_core::Document::parse(&src), 60, rows);
                let floor = base.text_y() + base.text_h();
                assert!(
                    floor <= rows - 2,
                    "{rows}: the status and hint rows are below"
                );
                let byte = u32::try_from(base.doc.text.find("[^n]").unwrap()).unwrap();
                for y in base.text_y()..floor {
                    let mut a =
                        App::new("t.md".into(), carrel_core::Document::parse(&src), 60, rows);
                    update(&mut a, Action::FootnotePeek { at: (4, y), byte });
                    let (_, painted) = paint(&a);
                    let boxes: Vec<Zone> = painted
                        .targets
                        .as_slice()
                        .iter()
                        .filter(|t| t.z == Z_MENU && t.action == Action::Absorb)
                        .map(|t| t.zone)
                        .collect();
                    let room = (floor - y - 1).max(y - a.text_y().min(y));
                    let Some(z) = boxes.first() else {
                        assert!(
                            room < 4,
                            "{rows} rows, mark on {y}: no box, with {room} rows free"
                        );
                        continue;
                    };
                    let ctx = format!("{rows} rows, mark on {y}, short {short}: {z:?}");
                    assert!(z.y + z.h <= floor, "over the footer: {ctx}");
                    assert!(!(z.y..z.y + z.h).contains(&y), "over its mark: {ctx}");
                    // What the box says it shows is what it has room for,
                    // and the keys agree with what is drawn.
                    let v =
                        a.peek
                            .as_ref()
                            .unwrap()
                            .view(&a.doc, a.peek_fit(), a.cols, a.peek_page());
                    assert_eq!(usize::from(z.h) - 3, v.lines.len(), "{ctx}");
                    assert_eq!(a.peek_scrolls().is_some(), v.above + v.below > 0, "{ctx}");
                }
            }
        }
    }

    /// A peek opened, scrolled both ways and repainted at every size down to
    /// one cell never panics — with a footnote whose words divide and whose
    /// token is cut, so the box's `-` and `↩` stages run at every width,
    /// with the page's hyphenation on. Ported from a review probe of the
    /// tiny-window paths.
    #[test]
    fn a_peek_at_any_size_never_panics() {
        const SIZES: &[(u16, u16)] = &[
            (1, 1),
            (2, 1),
            (1, 2),
            (2, 2),
            (3, 3),
            (4, 3),
            (5, 4),
            (8, 4),
            (9, 4),
            (10, 3),
            (12, 5),
            (20, 4),
            (30, 6),
            (5, 10),
            (1, 30),
            (80, 2),
            (80, 24),
        ];
        let src = format!(
            "---\nlang: en\n---\n\nBody[^n] with #tag here.\n\n[^n]: incomprehensibilities \
             {}\n\n    - one\n    - two\n\n    > quote\n\n    ```\n    {}\n    ```\n",
            "0123456789abcdef".repeat(8),
            "code ".repeat(20)
        );
        let mut fails = Vec::new();
        for &(c, r) in SIZES {
            for at in [
                (0u16, 0u16),
                (c.saturating_sub(1), r.saturating_sub(1)),
                (c / 2, r / 2),
            ] {
                let res = std::panic::catch_unwind(|| {
                    let mut a = App::new("t.md".into(), carrel_core::Document::parse(&src), c, r);
                    a.on_resize(c, r);
                    let byte = u32::try_from(a.doc.text.find("[^n]").unwrap()).unwrap();
                    update(&mut a, Action::FootnotePeek { at, byte });
                    paint(&a);
                    update(&mut a, Action::PeekScroll(3));
                    paint(&a);
                    update(&mut a, Action::PeekScroll(-5));
                    paint(&a);
                    a.on_resize(c, r);
                    paint(&a);
                });
                if res.is_err() {
                    fails.push(format!("peek {c}x{r} at {at:?}"));
                }
            }
        }
        assert!(fails.is_empty(), "{fails:#?}");
    }

    /// A footnote longer than its box says so with `↑/↓` beside the count,
    /// and each arrow is a button doing what its key does while the box is
    /// up — `PeekScroll(∓1)`, which is what `App::peek_key` makes of `↑`
    /// and `↓`. A box that fits shows neither arrow nor button: its keys
    /// are the page's, and an arrow there would promise otherwise.
    #[test]
    fn a_long_footnote_box_paints_its_arrows_as_buttons_and_a_short_one_none() {
        let open = |lines: usize, cols: u16, rows: u16| {
            let note = (0..lines)
                .map(|i| format!("note line {i}"))
                .collect::<Vec<_>>()
                .join("\n\n    ");
            let src = format!("Body[^n] text.\n\n[^n]: {note}\n");
            let mut a = App::new(
                "t.md".into(),
                carrel_core::Document::parse(&src),
                cols,
                rows,
            );
            let byte = u32::try_from(a.doc.text.find("[^n]").unwrap()).unwrap();
            update(&mut a, Action::FootnotePeek { at: (4, 0), byte });
            a
        };
        // In the box: the footer, which names the box too, has its own chip.
        let peek_buttons = |painted: &Painted| -> Vec<Action> {
            painted
                .targets
                .as_slice()
                .iter()
                .filter(|t| matches!(t.action, Action::PeekScroll(_)) && t.z == Z_MENU)
                .map(|t| t.action)
                .collect()
        };
        // `↑/↓ N more` wide; `↑↓ N more` at 30 columns, where the slash was
        // what cut the word to `mor`; at 26 the count gives way whole.
        for (cols, rows, counted) in [
            (60, 20, true),
            (80, 24, true),
            (30, 8, true),
            (26, 8, false),
        ] {
            let a = open(40, cols, rows);
            assert!(a.peek_scrolls().is_some(), "{cols}x{rows}");
            let (buf, painted) = paint(&a);
            let z = a
                .peek
                .as_ref()
                .unwrap()
                .zone(&a.doc, a.peek_fit(), cols, a.peek_page());
            let y = z.y + z.h - 2;
            let row = row_text(&buf, y, z.x, z.x + z.w);
            for (glyph, want) in [
                ("\u{2191}", Action::PeekScroll(-1)),
                ("\u{2193}", Action::PeekScroll(1)),
            ] {
                let (x, _) = row
                    .iter()
                    .find(|(_, s)| s == glyph)
                    .unwrap_or_else(|| panic!("{cols}x{rows}: no {glyph} in {row:?}"));
                assert_eq!(
                    painted.targets.hit(*x, y).map(|h| h.action),
                    Some(want),
                    "{cols}x{rows}: {glyph} is a button for its key"
                );
            }
            let text: String = row.iter().map(|(_, s)| s.as_str()).collect();
            if counted {
                assert!(
                    text.contains("more"),
                    "{cols}x{rows}: the count stays, whole: {text:?}"
                );
            } else {
                assert!(
                    !text.contains("mor") && !text.contains(" 7"),
                    "{cols}x{rows}: no count rather than a cut one: {text:?}"
                );
            }
            assert_eq!(peek_buttons(&painted).len(), 2, "{cols}x{rows}");
        }
        let a = open(1, 60, 20);
        assert_eq!(a.peek_scrolls(), None);
        let (buf, painted) = paint(&a);
        let z = a
            .peek
            .as_ref()
            .unwrap()
            .zone(&a.doc, a.peek_fit(), 60, a.peek_page());
        for y in z.y..z.y + z.h {
            for (_, s) in row_text(&buf, y, z.x, z.x + z.w) {
                assert!(
                    s != "\u{2191}" && s != "\u{2193}",
                    "an arrow over a box that fits"
                );
            }
        }
        assert_eq!(peek_buttons(&painted), [] as [crate::action::Action; 0]);
    }
}
