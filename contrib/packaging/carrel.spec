# Fedora COPR spec. Build with `copr-cli buildscm` — NOT `copr-cli build`, which wants an
# .src.rpm and so needs rpmbuild locally. The exact command is in ../packaging/README.md.
#
# Nothing here needs a network once the sources are down. Fedora has no Blood, so
# the pinned release of it is a source, checked against blood/toolchain.sha256;
# so are the four Blood packages Carrel uses, which blood/package.lock checks.
# `blood run` is the program in scripts/, which does everything after that.
%global blood 0.0.25
# `rpmbuild --with desktop` also makes carrel-gtk.
%bcond desktop 0
Name:           carrel
Version:        2027.1.1
Release:        1%{?dist}
Summary:        A quiet place to read your markdown — a terminal markdown reader
# Carrel's code, and that ported or embedded in it: THIRD-PARTY-NOTICES.
License:        (MIT OR Apache-2.0) AND MIT AND Apache-2.0 AND BSD-3-Clause AND Unicode-3.0 AND Unicode-DFS-2016 AND FSFAP-no-warranty-disclaimer AND Knuth-CTAN
URL:            https://github.com/VaHughes/carrel
Source0:        %{url}/archive/v%{version}/carrel-%{version}.tar.gz
Source1:        %{url}/releases/download/v%{version}/carrel-blood-packages.tar.xz
Source2:        https://github.com/anomalyco/blood/releases/download/v%{blood}/blood-%{blood}-linux-x86_64.tar.gz
Source3:        https://github.com/anomalyco/blood/releases/download/v%{blood}/blood-%{blood}-linux-arm64.tar.gz
# What Blood runs on.
ExclusiveArch:  x86_64 aarch64
BuildRequires:  clang >= 16
BuildRequires:  xz
%if %{with desktop}
BuildRequires:  gtk4-devel >= 4.10
BuildRequires:  webkitgtk6.0-devel >= 2.44
%endif
# Blood strips the program itself and writes no debug information.
%global debug_package %{nil}

%description
Carrel is a free and open-source terminal markdown reader: search that
survives reflow and terminal resize, 17 themes, card view for wide tables,
mermaid box art, wikilinks, and a home screen that lists the markdown
around you.

%if %{with desktop}
%package gtk
Summary:        A quiet place to read your markdown — a desktop markdown reader
License:        (MIT OR Apache-2.0) AND MIT AND Apache-2.0 AND BSD-3-Clause AND Unicode-3.0 AND Unicode-DFS-2016 AND FSFAP-no-warranty-disclaimer AND Knuth-CTAN AND OFL-1.1

%description gtk
Carrel's desktop reader: markdown in a window, with the same search, folder and
reading places as the terminal one.
%endif

%prep
%autosetup -n carrel-%{version} -p1

%global ready %{expand:
export HOME=%{_builddir}/home XDG_CACHE_HOME=%{_builddir}/cache BLOOD_TOOLCHAIN=local BLOOD_CPU=generic
export CARREL_PACKAGES=%{SOURCE1}
%ifarch x86_64
export PATH=$(scripts/install-toolchain.sh %{_builddir}/blood %{SOURCE2}):$PATH
%else
export PATH=$(scripts/install-toolchain.sh %{_builddir}/blood %{SOURCE3}):$PATH
%endif
}

%build
%{ready}
blood run -- build
%{?with_desktop:blood run -- build --desktop}

%install
%{ready}
export DESTDIR=%{buildroot} PREFIX=%{_prefix}
blood run -- install
%{?with_desktop:blood run -- install --desktop}

%check
%{ready}
blood run -- test %{?with_desktop:--desktop}

%files
%{_bindir}/carrel
%{_datadir}/applications/carrel.desktop
%{_datadir}/icons/hicolor/256x256/apps/carrel.png
%{_mandir}/man1/carrel.1*
%{_datadir}/bash-completion/completions/carrel
%{_datadir}/zsh/site-functions/_carrel
%{_datadir}/fish/vendor_completions.d/carrel.fish
%license %{_datadir}/licenses/carrel/
%doc README.md CHANGELOG.md

%if %{with desktop}
%files gtk
%{_bindir}/carrel-gtk
%{_prefix}/lib/carrel-gtk/
%{_datadir}/applications/org.carrel.Reader.desktop
%{_datadir}/icons/hicolor/256x256/apps/org.carrel.Reader.png
%{_mandir}/man1/carrel-gtk.1*
%license %{_datadir}/licenses/carrel-gtk/
%endif

%changelog
* Fri Jan 01 2027 Joshua Hughes <hughes238@gmail.com> - 2027.1.1-1
- Rewritten in Blood: the same documents, keys, settings and notes
- Searching across files is faster and finds matches it used to pass over
- A global git ignore file no longer hides documents from the list

* Sat Dec 26 2026 Joshua Hughes <hughes238@gmail.com> - 2026.12.26-1
- Concurrent readers keep each other's settings; a failed save is reported
- Plain output on dumb terminals; partial stdin is kept when a read fails
- Size limits count decoded text; library search memory is bounded

* Wed Dec 09 2026 Joshua Hughes <hughes238@gmail.com> - 2026.12.9-1
- One rule for links and images in both readers; an image whose
  address carries a query or an escaped space now shows in the terminal
- The GTK desktop reader ships in the source tree, built separately

* Tue Nov 24 2026 Joshua Hughes <hughes238@gmail.com> - 2026.11.24-3
- Also carry the pty drivers' fix: read the terminal's last bytes after
  the reader exits, before asserting on them

* Tue Nov 24 2026 Joshua Hughes <hughes238@gmail.com> - 2026.11.24-2
- Carry the pty test guard as a patch: the tag's %%check ran script(1),
  which COPR's build root does not have

* Tue Nov 24 2026 Joshua Hughes <hughes238@gmail.com> - 2026.11.24-1
- Two adversarial bug hunts: about 200 defects fixed, crashes included
- carrel-state: shared reader state split out for the coming GUI

* Wed Oct 21 2026 Joshua Hughes <hughes238@gmail.com> - 2026.10.21-1
- Inline #tags, hyphenation in ten languages, the whole footnote
- Search through smart punctuation; Debian and Ubuntu packages

* Thu Oct 08 2026 Joshua Hughes <hughes238@gmail.com> - 2026.10.8-1
- Closing a terminal no longer crashes carrel; piped input shows again
- One pane at a time, the frontmatter card rebuilt, wide code unclipped

* Wed Sep 23 2026 Joshua Hughes <hughes238@gmail.com> - 2026.9.23-1
- Image lightbox, highlights and notes, word diffs and scrolling tables
- Reader navigation, settings, tutorial and unlocked cargo install fix

* Thu Sep 03 2026 Joshua Hughes <hughes238@gmail.com> - 2026.9.3-1
- Click-first: links, headings, fold markers, pane rows, the home list
  and the path row above it are all clickable
- Footer hints are buttons, painted as chips; the status row has a
  home icon and a menu launcher
- Right-click opens a context menu for what is under the pointer, or
  the global menu anywhere else; every menu row shows its key
- What the pointer is over lights up; a one-line hint on the first run
- A clicked URL is copied to the clipboard, never opened
- --no-mouse flag and mouse = false config key hand the pointer back
- Four click-reachable bugs fixed: scrollbar and margin hit-tests
  bounded, pane keys consistent between entry points, double-click slack
* Tue Sep 01 2026 Joshua Hughes <hughes238@gmail.com> - 2026.9.1-1
- An adversarial audit of the whole tree: hostile documents, malformed
  input, signals and a real pty, with a regression test for every fix
- A link resolving outside the library asks before it opens
- carrel FILE PATTERN exits 1 when nothing matched, as grep does
- An unknown or misplaced option, or a width that is not a number, is
  an error instead of being read as a filename
- The directory picker opens on the directory carrel was run from
- Minimum supported Rust is 1.95

* Mon Aug 31 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.31-1
- The home screen notices files written while it is up: a new document
  appears, a deleted one leaves, an edited one moves up the list
- The directory picker opens holding the directory you are already in,
  instead of an empty input meaning the filesystem root

* Thu Aug 27 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.27-1
- The logo, the demo and three links render on the crates.io page again;
  they had resolved against the crate's subdirectory, not the repo root
- The AUR .SRCINFO no longer disagrees with its PKGBUILD about which tag
  to fetch; this spec's changelog regained two skipped releases

* Wed Aug 26 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.26-1
- <details> blocks fold like sections; % jumps between a footnote and its
  definition; l lists what a note links out to, " lists your bookmarks
- Fuzzy-matching pickers; document card (I); paragraph spotlight (S);
  read-aloud (A); navigable task lists; carrel --render styles a pipe

* Sat Aug 22 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.22-1
- Continue reading on the home screen; bookmarks; the outline in the margin
- Backlinks (L) and frontmatter titles in the file list
- Scrolling fast no longer eats characters; every frame is one synchronized
  update; the man page documents every reader key again

* Fri Aug 21 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.21-1
- Diffs read as documents; git pager support
- Follow mode for growing documents; copy a code block with y
- Attached superscripts (x^2^, H~2~O); home-screen scroll and picker fixes
- Windows declined; no Windows binaries are planned

* Thu Aug 20 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.20-1
- Pipe into carrel and it streams as the producer writes; a sticky heading
  breadcrumb; section folding with za/zM/zR and click-a-heading; and a
  Homebrew formula on every release.

* Mon Aug 17 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.17-2
- Patch the picker round-trip test to pin the painter's clipping contract;
  it failed only under COPR's deep /builddir working tree.

* Mon Aug 17 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.17-1
- A 90-column reading measure with full-bleed tables and code, clickable
  home list and directory picker, time remaining in the status bar, and
  Esc clears accepted-search highlights.

* Sun Aug 16 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.16-1
- Frontmatter as a metadata card, LaTeX math, definition lists, --version,
  man page and shell completions, and the Q16 conformance suite.

* Wed Aug 12 2026 Joshua Hughes <hughes238@gmail.com> - 2026.8.12-1
- Initial package.
