# Carrel desktop reader

A window for reading Markdown, built on the same document model and search as the
terminal reader. It is a preview: it builds from source and is not yet in the release
packages.

## Build and run

Install Clang 16 or later, GTK 4.10 or later and WebKitGTK 6 (2.44 or later), with their
development files. From the repository root:

```sh
export PATH="$(scripts/install-toolchain.sh ~/.cache/carrel-blood):$PATH"
blood run -- build --desktop
target/blood/carrel-gtk README.md
```

The first line fetches the Blood compiler that Carrel is built with and checks it.
`blood run -- install --desktop` installs the program with its desktop entry, icon, man page and
license texts; `PREFIX` says where.

Launch it without a filename to see the home page, with a folder to read in that folder,
or drop either on the window. It reads local text files up to 16 MiB.

## What it does

- **A home page**: the document you were reading and how far you got, the others you read
  lately, the folder at a glance (how many documents, what changed this week, hours of
  reading, and a shelf with one book per subfolder), what changed last, and the folders
  you read in before. Click a book to find its folder in the sidebar.
- **A sidebar with the whole folder**: every Markdown document in it and in the folders
  below, indented. Click a folder to fold it, a document to read it, or type part of a
  name or path to find it. New and deleted files show up by themselves. The folder is the
  one the terminal reader uses; choosing another changes it for both.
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
- **Headings**: the sidebar's other tab lists the headings and marks the section you are in. Click a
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
- **A lamp** for light and dark. Lit is dark. Until you turn it yourself it follows your desktop; after
  that it stays as you left it.
- **Motion that stays out of the way**: a card grows into its page, a page shrinks back
  into its card, folders unroll. Every one can be interrupted, none runs while nothing
  happens, and all are off when your desktop asks for reduced motion.

## Keys

| Key | Does |
|---|---|
| `Alt+Home` | The home page |
| `Ctrl+Shift+O` | Choose a folder to read in |
| `Ctrl+P` | Find a document in the folder; `Enter` opens the best match, `Down` goes into the list |
| Arrow keys in the folder | Move; `Right` unfolds, `Left` folds or goes to the folder above, `Enter` opens |
| `Ctrl+O` | Open a file |
| `Ctrl+F`, or `/` in the page | Find; `Enter` and `Shift+Enter` step through matches, `F3` finds the next one, `Esc` closes |
| `Alt+Left` | Back, and from the first document to the home page |
| `F9` | Show or hide the sidebar |
| `Ctrl+L` | Light or dark |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | Larger, smaller, usual text |
| `Ctrl+R` or `F5` | Reload the file |
| `Ctrl+W` or `Ctrl+Q` | Close the window |
| `F1` | The list of keys |
| `Tab` | Move between links in the page; `Ctrl+Tab` leaves the page for the rest of the window |

## What a document can and cannot do

A document is treated as untrusted. Its own scripts, styles and embedded HTML are
removed before display, the page's content security policy allows no scripts, network
requests or frames, and the reader never navigates away from the page it built.
Images load only from inside the folder you are reading (the git work tree when there
is one, otherwise the document's folder; a loose file in your home folder is read on its
own); any other image shows its alt text, and a link out of that folder asks first.

The reader has no script of its own either. Its side of the page is a small library in Blood,
`blood/page`, which WebKit loads into the page's process. It works in an isolated world: it
paints search matches, scrolls to positions the program computes, and reports the reading
position back. The library is a file beside the program, so `carrel-gtk` alone does not make a
whole installation: `blood run -- build --desktop` leaves it in `target/blood/carrel-gtk-page`, and
`blood run -- install --desktop` puts it in `PREFIX/lib/carrel-gtk`.

## What it keeps

Reading places, the folder and the recent folders are the terminal reader's own files. The
desktop adds a `viewed` file beside them in `$XDG_STATE_HOME/carrel` (the last 60 documents
opened), two settings in `$XDG_CONFIG_HOME/carrel/config` (`gtk.lamp`, `gtk.zoom`), and a copy
of its fonts and icons in `$XDG_CACHE_HOME/carrel`.

The typefaces are Caprasimo, Figtree and Literata, under the SIL Open Font License; the
license texts are in [`assets/fonts/`](assets/fonts/).

Set `CARREL_GTK_DEBUG=1` to print what the page reports on standard error.
