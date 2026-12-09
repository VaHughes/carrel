# Carrel desktop reader

A window for reading Markdown, built on the same document model and search as the
terminal reader. It is a preview: it builds from source and is not yet in the release
packages.

## Build and run

Install Rust, GTK 4.10 or later and WebKitGTK 6 (2.44 or later), including their
development files and pkg-config. From the repository root, open a document with

```sh
cargo run --locked --manifest-path frontends/carrel-gtk/Cargo.toml -- README.md
```

Launch it without a filename to see the welcome page, then choose **Open…** or drop a
Markdown file on the window. It reads local text files up to 16 MiB.

## What it does

- **Reads the document as it was written**: headings, nested lists and task lists,
  block quotes and alerts, real tables, code in color, inline and display math as text,
  footnotes and front matter. A `.diff` or `.patch` reads as a document with one section
  per file.
- **Links**: a link to another Markdown file opens it, landing on its heading when the
  link names one. A `[[wikilink]]` opens the note of that name beside the document, or
  a path to one elsewhere in the folder you are reading (`[[../notes/Plan]]`); **Back**
  returns to where you were. A web address is copied to the
  clipboard, never opened: paste it into your browser. A link that leads out of the
  folder you are reading asks first.
- **Outline**: the sidebar lists the headings and marks the section you are in. Click a
  heading, or move to it with the arrow keys and press Enter. It opens on its own for a
  document with two or more headings.
- **Find**: matches are painted in the page, with the current one picked out and a
  count beside the box. Search works exactly as it does in the terminal reader.
- **Your place is kept**: reopening a document returns to where you stopped, and the
  terminal reader shares the same record, so a document left in one opens at the same
  place in the other. The status line shows how far through you are and the reading
  time left.
- **Live reload**: when the file changes on disk, the page updates in place and keeps
  your place. If the file is deleted, the last version read stays on screen, and the
  status line says so.
- **Light and dark** follow your GTK theme.

## Keys

| Key | Does |
|---|---|
| `Ctrl+O` | Open a file |
| `Ctrl+F`, or `/` in the page | Find; `Enter` and `Shift+Enter` step through matches, `F3` finds the next one, `Esc` closes |
| `Alt+Left` | Back |
| `F9` | Show or hide the outline |
| `Ctrl+R` or `F5` | Reload the file |
| `Ctrl+W` or `Ctrl+Q` | Close the window |
| `Tab` | Move between links in the page; `Ctrl+Tab` leaves the page for the toolbar and the outline |

## What a document can and cannot do

A document is treated as untrusted. Its own scripts, styles and embedded HTML are
removed before display, the page's content security policy allows no scripts, network
requests or frames, and the reader never navigates away from the page it built.
Images load only from inside the folder you are reading (the git work tree when there
is one, otherwise the document's folder; a loose file in your home folder is read on its
own); any other image shows its alt text, and a link out of that folder asks first.

WebKit's page API is only reachable from JavaScript, so the reader injects one small
fixed script, `src/controller.js`, into an isolated world: it paints search matches,
scrolls to positions the Rust side computes, and reports the reading position back.

Set `CARREL_GTK_DEBUG=1` to print what the page reports on standard error.
