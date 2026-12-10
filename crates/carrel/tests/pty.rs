//! Tier 4 of the testing strategy (testing-strategy research, Q34 in the notes repo): the automated pty smoke.
//!
//! `TestBackend` cannot reach PTY behaviour — TTY detection, the alternate
//! screen, raw-mode entry/exit, the real event loop. Those failures have
//! bitten before (`Picker::from_query_stdio` hung the binary; a detached pty
//! reported 0×0 and rendered nothing), and until 2026-08-12 the only guard
//! was a manual `script` invocation in a developer's shell. This test IS that
//! smoke, checked in: it runs the real binary inside a pty that `script`(1)
//! allocates, feeds it keystrokes, and asserts on the raw byte stream.
//!
//! Unix-only by nature; CI's ubuntu runner has `script` (util-linux). If the
//! host lacks it, the test skips loudly rather than failing falsely.
#![cfg(unix)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

/// Run the built binary inside a real pty, typing `keys` after a beat.
/// Returns the raw captured terminal stream (escapes and all).
fn pty_run(args: &str, keys: &str, dir: &Path) -> String {
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = dir.join("pty-capture");
    let cfg = dir.join("cfg");
    let state = dir.join("state");
    let cache = dir.join("cache");
    // `script` gives the child a real pty; the subshell delays the keys so
    // the app is up before they arrive. Every XDG dir AND `HOME` point at the
    // scratch dir — a test must never be able to touch the real config or
    // positions. `XDG_CACHE_HOME` and `HOME` were missing, so the suite was
    // writing `index-*` files into the developer's own ~/.cache/carrel and
    // enumerating their home directory through the picker's default roots.
    //
    // `timeout` because `status()` blocks unboundedly and `cargo test` has no
    // per-test limit: the hang this whole tier exists to catch would otherwise
    // burn a CI job for six hours instead of failing.
    let cmd = format!(
        "( sleep 1; printf '{keys}' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin} {args}' '{}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        cache.display(),
        dir.display(),
        out.display(),
    );
    let status = Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(dir)
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    captured(&out)
}

/// Like [`pty_run`], but `then` is typed only once `until` has appeared in
/// what the program wrote (or ten seconds have passed, so a regression fails
/// on its assertion instead of hanging).
///
/// For a key that must not race the effect of the one before it: a click on
/// the path row starts a scan of the new folder, and a `q` sent in the same
/// write quit before that scan painted, often enough under load to fail one
/// run in a few. Waiting a fixed beat instead only moves the race.
fn pty_run_until(args: &str, keys: &str, until: &str, then: &str, dir: &Path) -> String {
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = dir.join("pty-capture");
    let cfg = dir.join("cfg");
    let state = dir.join("state");
    let cache = dir.join("cache");
    // `script -f` flushes the capture as output arrives, which is what lets
    // the key feeder watch it.
    let cmd = format!(
        "( sleep 1; printf '{keys}'; i=0; \
           while [ $i -lt 100 ] && ! grep -qF '{until}' '{out}' 2>/dev/null; do \
             sleep 0.1; i=$((i+1)); done; \
           printf '{then}' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -fqec 'stty rows 20 cols 76; {bin} {args}' '{out}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        cache.display(),
        dir.display(),
        out = out.display(),
    );
    let status = Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(dir)
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    captured(&out)
}

/// What the program wrote to the pty, without `script`'s own header line.
///
/// util-linux `script` opens its typescript with `Script started on …
/// [COMMAND="…"]`, which echoes the whole command — so a test that pipes
/// `printf "# Piped"` into the reader and then looks for `Piped` found it in
/// the header and passed while nothing piped was ever shown (2026-09-30 to
/// 2026-10-08). Every capture goes through here, so no assertion can match
/// its own command line.
fn captured(out: &Path) -> String {
    let raw = std::fs::read_to_string(out).unwrap_or_default();
    match raw.strip_prefix("Script started") {
        Some(rest) => rest
            .split_once('\n')
            .map_or(String::new(), |(_, r)| r.to_string()),
        None => raw,
    }
}

fn script_available() -> bool {
    Command::new("script")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Like [`pty_run`], but the whole shell command inside the pty is given —
/// so a document pipe can feed the binary while keys arrive via the pty
/// (crossterm falls back to `/dev/tty` when stdin is not a terminal).
fn pty_run_cmd(cmd_in_pty: &str, keys: &str, delay: &str, dir: &Path) -> String {
    let out = dir.join("pty-capture");
    let cfg = dir.join("cfg");
    let state = dir.join("state");
    let cache = dir.join("cache");
    let cmd = format!(
        "( sleep {delay}; printf '{keys}' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {cmd_in_pty}' '{}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        cache.display(),
        dir.display(),
        out.display(),
    );
    let status = Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(dir)
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    captured(&out)
}

#[test]
fn dumb_terminals_read_without_control_sequences() {
    if !script_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("sample.md"), "# Sample heading").unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    for (args, expected) in [
        ("sample.md", "Sample heading"),
        ("- < sample.md", "Sample heading"),
        ("--render sample.md", "Sample heading"),
        (".", "sample.md"),
        ("--tutorial", "Carrel"),
    ] {
        let raw = pty_run_cmd(
            &format!("NO_COLOR= TERM=dumb {bin} {args}"),
            "q",
            "0.2",
            d.path(),
        );
        assert!(
            raw.to_lowercase().contains(&expected.to_lowercase()),
            "{raw}"
        );
        assert!(!raw.contains('\x1b'), "{raw}");
    }
}

#[test]
fn a_piped_document_enters_the_tui_and_leaves_it() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let cap = pty_run_cmd(
        &format!("sh -c \"printf \\\"# Piped\\n\\nhello stream\\n\\\" | {bin}\""),
        "q",
        "1",
        d.path(),
    );
    assert!(cap.contains("\u{1b}[?1049h"), "enters the alternate screen");
    assert!(cap.contains("\u{1b}[?1049l"), "and leaves it");
    assert!(cap.contains("Piped"), "renders the piped heading");
    assert!(cap.contains("(stdin"), "the label says where it came from");
}

#[test]
fn a_slow_producer_streams_into_a_live_reader() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let cap = pty_run_cmd(
        &format!(
            "sh -c \"( printf \\\"# One\\n\\n\\\"; sleep 2; printf \\\"two arrived\\n\\\" ) | {bin}\""
        ),
        "q",
        "3",
        d.path(),
    );
    assert!(cap.contains("One"), "the first chunk painted");
    // One word, not the phrase: ratatui skips the unchanged blank between
    // `two` and `arrived` with a cursor move, so the phrase is never in the
    // byte stream even when it is on screen.
    assert!(
        cap.contains("arrived"),
        "the second chunk landed in the live reader"
    );
    assert!(cap.contains("\u{1b}[?1049l"), "and it exits cleanly");
}

#[test]
fn dash_on_a_terminal_refuses_with_a_note() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    // stdin IS the pty here: `carrel -` must refuse rather than wait on a
    // pipe that is really a keyboard. The pty merges stderr into the
    // capture, and `script` propagates nothing useful, so the exit code is
    // echoed into the stream instead of asserted on the harness.
    let out = d.path().join("cap");
    let cmd = format!(
        "XDG_CONFIG_HOME='{0}' XDG_STATE_HOME='{0}' XDG_CACHE_HOME='{0}' HOME='{0}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin} - ; echo RC=$?' '{1}' >/dev/null 2>&1",
        d.path().display(),
        out.display(),
    );
    Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .status()
        .expect("sh runs");
    let cap = captured(&out);
    assert!(
        cap.contains("stdin is a terminal"),
        "the refusal names the reason: {cap}"
    );
    assert!(cap.contains("RC=1"), "and exits nonzero: {cap}");
}

#[test]
fn the_reader_enters_the_alternate_screen_paints_and_leaves() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Title\n\nbody text\n").unwrap();

    let raw = pty_run("doc.md", "q", d.path());

    // In, painted, out — the exact trio the manual smoke always checked.
    assert!(
        raw.contains("\x1b[?1049h"),
        "must ENTER the alternate screen"
    );
    assert!(
        raw.contains("\x1b[?1049l"),
        "must LEAVE the alternate screen — a stuck terminal is the worst bug a TUI can ship"
    );
    assert!(raw.contains("Title"), "the document must actually paint");
    assert!(
        raw.contains("╭●"),
        "the lamplight footer must be lit on a fresh config"
    );
}

#[test]
fn auto_read_drifts_to_the_end_without_a_resize() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    // A little longer than the 20-row pty, so reaching the end takes real
    // ticks (AUTO_READ_MS is 300) but not many of them.
    let body = "a paragraph to scroll past\n\n".repeat(12);
    std::fs::write(d.path().join("doc.md"), format!("# Drift\n\n{body}")).unwrap();

    // Press `A`, wait for the drift, then quit. No resize event is ever
    // delivered — which is the whole point: the tick used to be nested inside
    // the debounced-resize branch, so auto-read advanced only while a window
    // was being dragged, and the end-of-document note never arrived at all.
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cfg = d.path().join("cfg");
    let state = d.path().join("state");
    let cache = d.path().join("cache");
    let cmd = format!(
        "( sleep 1; printf 'A'; sleep 6; printf 'q' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 40 script -qec 'stty rows 20 cols 76; {bin} doc.md' '{}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        cache.display(),
        d.path().display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);

    assert!(
        raw.contains("auto-read"),
        "pressing A must announce itself: {raw:?}"
    );
    assert!(
        raw.contains("the end"),
        "auto-read must reach the end on its own clock, with no resize to ride"
    );
}

/// The same drift in a document opened from the file list, which runs in
/// the home loop: that loop had no auto-read clock, so `A` announced itself
/// and then scrolled nothing.
#[test]
fn auto_read_drifts_in_a_document_opened_from_the_file_list() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let body = "a paragraph to scroll past\n\n".repeat(12);
    std::fs::write(d.path().join("doc.md"), format!("# Drift\n\n{body}")).unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cmd = format!(
        "( sleep 1.5; printf '\\r'; sleep 1.5; printf 'A'; sleep 6; printf 'Q' ) | \
         XDG_CONFIG_HOME='{dir}/cfg' XDG_STATE_HOME='{dir}/state' XDG_CACHE_HOME='{dir}/cache' \
         HOME='{dir}' timeout 40 script -qec 'stty rows 20 cols 76; {bin}' '{out}' >/dev/null 2>&1",
        dir = d.path().display(),
        out = out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);
    assert!(
        raw.contains("auto-read"),
        "pressing A must announce itself: {raw:?}"
    );
    assert!(
        raw.contains("the end"),
        "auto-read must reach the end in a document opened from the list too"
    );
}

#[test]
fn a_signal_still_hands_the_terminal_back() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    // A marker unique to this run, so the killer below cannot reach another
    // test's reader. carrel must run in the FOREGROUND — backgrounded, it is
    // in a background process group and takes the non-tty path instead.
    let marker = format!(
        "doc-sig-{}.md",
        d.path().file_name().unwrap().to_string_lossy()
    );
    std::fs::write(d.path().join(&marker), "# Title\n\nbody\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    // `Drop` covers ordinary exits and the panic hook covers panics; a
    // default-disposition signal ran neither and left the terminal in the
    // alternate screen with mouse capture on, needing `reset`. The pattern is
    // anchored so it matches carrel's own argv and not `script`'s, which
    // carries the same string inside its command argument.
    let cmd = format!(
        "( sleep 2; pkill -TERM -f '^{bin} {marker}$' ) & \
         XDG_CONFIG_HOME='{0}' XDG_STATE_HOME='{0}' XDG_CACHE_HOME='{0}' HOME='{0}' \
         timeout 30 script -qec 'stty rows 20 cols 76; {bin} {marker}' '{1}' >/dev/null 2>&1; \
         wait",
        d.path().display(),
        out.display(),
    );
    std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    let raw = captured(&out);

    assert!(
        raw.contains("\x1b[?1049h"),
        "the reader must have started: {raw:?}"
    );
    assert!(
        raw.contains("\x1b[?1049l"),
        "SIGTERM must still leave the alternate screen"
    );
    assert!(
        raw.contains("\x1b[?1000l") || raw.contains("\x1b[?1002l"),
        "…and must still disable mouse capture, which breaks scrollback and \
         selection if it is left on"
    );
    assert!(raw.contains("\x1b[?25h"), "…and must give the cursor back");
}

/// Closing the terminal a reader is open in must end it quietly, not abort it.
///
/// When the window goes, the kernel hangs up the pty: carrel gets SIGHUP and
/// every write to the terminal fails. `ratatui::restore` reports a failed
/// restore with `eprintln!`, which panics when stderr is that same dead
/// terminal; the panic hook restored again, panicked again, and the process
/// aborted and dumped core — a "carrel crashed" notification every time a
/// window holding it was closed, from 2026.9.1 to 2026-10-08.
#[test]
fn closing_the_terminal_ends_the_reader_without_an_abort() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let marker = format!(
        "doc-hup-{}.md",
        d.path().file_name().unwrap().to_string_lossy()
    );
    std::fs::write(d.path().join(&marker), "# Title\n\nbody\n").unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let status = d.path().join("status");
    // carrel's own stderr, kept: a panic here was once seen as a bare exit
    // status 101 with its message thrown away along with the pty's output.
    let stderr = d.path().join("stderr");
    // `script` owns the pty's master side; killing it outright is exactly a
    // closed window. The child shell ignores the hang-up so it lives to record
    // carrel's exit status; carrel installs its own SIGHUP handler, which
    // replaces the inherited disposition, so it still sees the signal.
    let cmd = format!(
        "( sleep 2; pkill -KILL -f '^script .*{marker}' ) & \
         XDG_CONFIG_HOME='{0}' XDG_STATE_HOME='{0}' XDG_CACHE_HOME='{0}' HOME='{0}' \
         timeout 30 script -qec 'trap \"\" HUP; stty rows 20 cols 76; RUST_BACKTRACE=1 {bin} {marker} 2>{2}; echo $? > {1}' /dev/null \
         >/dev/null 2>&1; wait",
        d.path().display(),
        status.display(),
        stderr.display(),
    );
    std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    // The hang-up is noticed on the watchdog's half-second clock.
    for _ in 0..50 {
        if status.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // Never leave an orphan spinning behind a failed run.
    let _ = std::process::Command::new("pkill")
        .args(["-KILL", "-f", &format!("^{bin} {marker}$")])
        .status();
    let code: i32 = std::fs::read_to_string(&status)
        .expect("carrel must exit when its terminal is closed, not spin on")
        .trim()
        .parse()
        .unwrap();
    // 128 + 6 is SIGABRT. The shell here ignores the hang-up, so no SIGHUP
    // reaches carrel either — this is the orphaned-reader case, ended by the
    // watchdog with 128 + 1, after a restore into a dead terminal (the abort).
    assert_ne!(code, 134, "carrel aborted when its terminal closed");
    assert!(
        code == 129,
        "unexpected exit status {code} after the terminal closed; carrel said:\n{}",
        std::fs::read_to_string(&stderr).unwrap_or_default()
    );
}

#[test]
fn every_frame_is_bracketed_in_a_synchronized_update() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Title\n\nbody text\n").unwrap();

    let raw = pty_run("doc.md", "jjjq", d.path());

    let begins = raw.matches("\x1b[?2026h").count();
    let ends = raw.matches("\x1b[?2026l").count();

    // Without a frame boundary the terminal is free to render a half-applied
    // update: a fast scroll rewrites most of the screen, the write spans a
    // refresh, and characters from the previous frame stay on screen where the
    // new one has not landed. Reproduced on both ghostty and foot.
    assert!(begins > 0, "frames must open a synchronized update");
    assert_eq!(
        begins, ends,
        "every synchronized update must be closed — an unbalanced one freezes the screen"
    );

    // The teeth: the paint has to be INSIDE the update, not merely near one.
    let open = raw.find("\x1b[?2026h").unwrap();
    let close = raw[open..]
        .find("\x1b[?2026l")
        .expect("an opened synchronized update must close");
    assert!(
        raw[open..open + close].contains("Title"),
        "the document must paint between begin and end, not outside them"
    );
}

#[test]
fn the_home_screen_survives_a_pty_round_trip_too() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.md"), "# A\n").unwrap();

    // No file argument: the home screen. Ctrl-C quits from any mode.
    let raw = pty_run("", "\\003", d.path());

    assert!(raw.contains("\x1b[?1049h"), "enters the alternate screen");
    assert!(raw.contains("\x1b[?1049l"), "leaves it again");
    assert!(
        raw.contains("carrel"),
        "the wordmark (splash or collapsed) must paint"
    );
}

/// The picker browses the directory the command was run in, through the real
/// binary — the half `App::launch_dir` cannot cover, because nothing but a
/// real run sets it.
///
/// The maintainer's report, 2026-09-01: with a saved `root =` on file, `d`
/// offered the last directory read in, so Enter left the directory you had
/// just `cd`-ed to. The unit tests inject `launch_dir`; if the binary ever
/// stops setting it, only this test notices.
#[test]
fn the_picker_opens_on_the_directory_the_command_was_run_in() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.md"), "# A\n").unwrap();
    // A saved root pointing somewhere else entirely — a sibling tempdir, not
    // a subdirectory, so neither path is a substring of the other and the
    // assertions below cannot pass by accident.
    let elsewhere = tempfile::tempdir().unwrap();
    let elsewhere = elsewhere.path();
    let cfg = d.path().join("cfg").join("carrel");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("config"),
        format!(
            "root = {}\nplace = {}\n",
            elsewhere.display(),
            elsewhere.display()
        ),
    )
    .unwrap();

    // `d` opens the picker, Ctrl-C leaves.
    let raw = pty_run("", "d\\003", d.path());

    // Compared by name, not by whole path: `/tmp` is a symlink on some hosts
    // and `current_dir` hands back the resolved one.
    let name = d.path().file_name().unwrap().to_string_lossy().into_owned();
    assert!(raw.contains("choose a folder"), "the picker must be up");
    assert!(
        raw.contains(&name),
        "the dialog must browse the working directory {name}",
    );
    assert!(raw.contains("· here"), "with where you are marked as here");
}

/// Searching and reading the results as a document, through the real binary:
/// type a query, `Tab` opens the hits as a document, Ctrl-C leaves.
///
/// The sleeps stage the keys — the background grep needs a beat to stream
/// its hits in before `Tab` can read them — the way the rescan smoke stages
/// its file write.
#[test]
fn search_results_read_as_a_document_end_to_end() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Doc\n\nthe needle sits here\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cfg = d.path().join("cfg");
    let state = d.path().join("state");
    let cmd = format!(
        "( sleep 2; printf '/needle'; sleep 3; printf '\\t'; sleep 1; printf '\\003' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin}' '{}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);

    assert!(
        raw.contains("Every line below is a link"),
        "the results document opened on the hits",
    );
    assert!(raw.contains("doc.md — 1 match"), "with a section per file");
}

/// `#` on the home screen reads every document's tags on a thread the EVENT
/// LOOP owns and opens what it found. The state layer's tests hand it a
/// finished scan; only a real run covers the driver that produces one — the
/// spawn, the drain, and the action it sends when the thread is done.
#[test]
fn tags_are_read_in_the_background_and_open_as_a_document() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    for (name, tags) in [("a.md", "[rust, notes]"), ("b.md", "[rust]")] {
        std::fs::write(
            d.path().join(name),
            format!("---\ntags: {tags}\n---\n\n# Doc\n"),
        )
        .unwrap();
    }
    std::fs::write(d.path().join("plain.md"), "# No tags here\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cmd = format!(
        "( sleep 2; printf '#'; sleep 2; printf '\\003' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin}' '{}' >/dev/null 2>&1",
        d.path().join("cfg").display(),
        d.path().join("state").display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);

    assert!(
        raw.contains("2 tags in 2 documents of the 3 read"),
        "the tags document opened, and says what it read",
    );
    assert!(raw.contains("rust (2)"), "with a section per tag");
    assert!(raw.contains("notes (1)"));
}

/// The same key from inside a document opened by name. There is no file list
/// behind it, so the driver has to walk the folder itself — in the OTHER
/// event loop, which is the half that tends to get forgotten.
#[test]
fn tags_open_from_inside_a_document_too() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    for (name, tags) in [("a.md", "[rust, notes]"), ("b.md", "[rust]")] {
        std::fs::write(
            d.path().join(name),
            format!("---\ntags: {tags}\n---\n\n# Doc\n"),
        )
        .unwrap();
    }
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cmd = format!(
        "( sleep 2; printf '#'; sleep 2; printf 'Q' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin} a.md' '{}' >/dev/null 2>&1",
        d.path().join("cfg").display(),
        d.path().join("state").display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);
    assert!(
        raw.contains("2 tags in 2 documents of the 2 read"),
        "the tags page opened from the reader"
    );
}

/// While a document is open, another one written in its folder is offered
/// on the status row. The chip and what it opens are unit-tested; the
/// watcher that notices is a thread and a timer in the event loop, and only
/// a real run has either.
#[test]
fn a_document_written_beside_the_open_one_is_announced() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("PLAN.md"), "# Plan\n\nbeing read\n").unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    // Open, let the watcher take its baseline, write a second document,
    // then wait out one polling interval.
    let cmd = format!(
        "( sleep 3; printf '# New\\n' > '{new}'; sleep 7; printf 'Q' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 90; {bin} PLAN.md' '{}' >/dev/null 2>&1",
        d.path().join("cfg").display(),
        d.path().join("state").display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
        new = d.path().join("CHANGELOG.md").display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);
    assert!(
        raw.contains("CHANGELOG.md"),
        "the status row named the document that was just written"
    );
}

/// A path pasted onto the file list arrives as ONE event, because the list
/// asks the terminal for bracketed paste — and opens that file. Without the
/// bracket the same bytes are forty keystrokes, the first of which (`/`)
/// opens the search prompt.
#[test]
fn a_path_pasted_onto_the_file_list_opens_it() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.md"), "# A\n\nthe first one\n").unwrap();
    std::fs::write(
        d.path().join("target.md"),
        "# Target\n\npasted and opened\n",
    )
    .unwrap();
    let path = d.path().join("target.md");
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    // The paste, a beat for the document to paint, then Ctrl-C — which
    // quits from either screen, so a paste that did nothing still exits.
    let cmd = format!(
        "( sleep 2; printf '\\033[200~{path}\\033[201~'; sleep 1; printf '\\003' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin}' '{}' >/dev/null 2>&1",
        d.path().join("cfg").display(),
        d.path().join("state").display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
        path = path.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);
    assert!(
        raw.contains("\u{1b}[?2004h"),
        "the list asks for bracketed paste"
    );
    assert!(
        raw.contains("pasted"),
        "the pasted path opened the document it names"
    );
}

/// `--tutorial` built its page with the constructor's defaults and then read
/// the config without laying out again, so the reader's text width, heading
/// bar and hyphenation did not apply to the one document meant to show them
/// the reader. Every other entry point relays out after the config.
#[test]
fn the_tutorial_wears_the_readers_settings() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let run = |config: &str| {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        std::fs::create_dir_all(cfg.join("carrel")).unwrap();
        std::fs::write(cfg.join("carrel/config"), config).unwrap();
        let bin = env!("CARGO_BIN_EXE_carrel");
        let out = d.path().join("pty-capture");
        let cmd = format!(
            "( sleep 2; printf 'q' ) | \
             XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
             timeout 60 script -qec 'stty rows 40 cols 40; {bin} --tutorial' '{}' >/dev/null 2>&1",
            cfg.display(),
            d.path().join("state").display(),
            d.path().join("cache").display(),
            d.path().display(),
            out.display(),
        );
        let status = std::process::Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .current_dir(d.path())
            .status()
            .expect("sh must run");
        assert!(status.success(), "the binary must exit cleanly");
        captured(&out)
    };
    // At forty columns the tutorial's opening paragraph divides `document`:
    // the head, then a style change for the dim hyphen. A setting that only
    // a relayout applies is what this needs — the chrome toggles are read
    // at paint and would pass either way. (If the tutorial's wording moves
    // the division, the control fails first and says so.)
    let divided = "Hdocu\u{1b}[";
    assert!(run("").contains(divided), "the control: divided by default");
    assert!(
        !run("hyphenate = false\n").contains(divided),
        "the tutorial ignored `hyphenate = false`"
    );
}

/// `carrel FILE:LINE` is the form a tool prints and an agent pastes. The
/// split is unit-tested; what only a real run covers is that the binary
/// hands the place to the reader, after the saved position and before the
/// first frame.
#[test]
fn a_line_on_the_command_line_opens_the_document_there() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut body = String::new();
    for i in 1..=120 {
        let _ = write!(body, "para-{i:03} is here\n\n");
    }
    std::fs::write(d.path().join("doc.md"), body).unwrap();
    // The control first — a run remembers where it stopped, and the next
    // bare open of this file would resume there.
    let raw = pty_run("doc.md", "q", d.path());
    assert!(raw.contains("para-001"), "a bare path opens at the top");
    assert!(!raw.contains("para-060"));
    // Paragraph 60 starts on source line 119.
    let raw = pty_run("doc.md:119", "q", d.path());
    assert!(raw.contains("para-060"), "opened at the line named");
    assert!(
        !raw.contains("para-001"),
        "and never painted the top of the document on the way"
    );
    // A place asked for outranks a place remembered: the run above left
    // its position saved at line 119.
    let raw = pty_run("doc.md:1", "q", d.path());
    assert!(raw.contains("para-001") && !raw.contains("para-060"));
}

/// The non-interactive half of the command line: what it says when it cannot
/// do what was typed, and what `--latest` picks.
#[test]
fn the_command_line_corrects_a_slip_and_finds_the_newest_document() {
    let bin = env!("CARGO_BIN_EXE_carrel");
    let d = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let out = std::process::Command::new(bin)
            .args(args)
            .current_dir(d.path())
            .env("XDG_CONFIG_HOME", d.path().join("cfg"))
            .env("XDG_STATE_HOME", d.path().join("state"))
            .env("XDG_CACHE_HOME", d.path().join("cache"))
            .env("HOME", d.path())
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the binary runs");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };

    let (ok, _, err) = run(&["--latest"]);
    assert!(!ok && err.contains("no markdown documents"), "{err}");

    let old = d.path().join("PLAN.md");
    let new = d.path().join("notes.md");
    std::fs::write(&old, "the older plan\n").unwrap();
    std::fs::write(&new, "the newer notes\n").unwrap();
    let day = std::time::Duration::from_hours(24);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - day)
        .unwrap();

    // Not a terminal, so the document prints as plain text.
    let (ok, out, err) = run(&["--latest"]);
    assert!(ok, "{err}");
    assert!(out.contains("the newer notes"), "{out}");
    let (_, out, _) = run(&["--latest", "."]);
    assert!(out.contains("the newer notes"), "an explicit folder: {out}");
    let (ok, _, err) = run(&["--latest", "PLAN.md"]);
    assert!(!ok && err.contains("is not a folder"), "{err}");

    // A folder saved for the file list is a library chosen once; `--latest`
    // is about where you are standing. With one saved it answered from
    // there, and handed back that tree's newest instead of this one's.
    let elsewhere = d.path().join("library");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("ancient.md"), "from the saved folder\n").unwrap();
    std::fs::create_dir_all(d.path().join("cfg/carrel")).unwrap();
    std::fs::write(
        d.path().join("cfg/carrel/config"),
        format!("root = {}\n", elsewhere.display()),
    )
    .unwrap();
    std::fs::File::options()
        .write(true)
        .open(elsewhere.join("ancient.md"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - day * 2)
        .unwrap();
    let here = d.path().join("proj");
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(here.join("fresh.md"), "written where I stand\n").unwrap();
    let out = std::process::Command::new(bin)
        .arg("--latest")
        .current_dir(&here)
        .env("XDG_CONFIG_HOME", d.path().join("cfg"))
        .env("XDG_STATE_HOME", d.path().join("state"))
        .env("XDG_CACHE_HOME", d.path().join("cache"))
        .env("HOME", d.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.contains("written where I stand"), "{out}");
    std::fs::remove_file(d.path().join("cfg/carrel/config")).unwrap();

    // A place is for a reader; a printer takes the file and ignores it.
    let (ok, out, err) = run(&["--plain", "PLAN.md:1"]);
    assert!(ok && out.contains("the older plan"), "{err}");
    // After `--`, everything is a name.
    std::fs::write(d.path().join("--latest"), "a file with a silly name\n").unwrap();
    let (ok, out, err) = run(&["--", "--latest"]);
    assert!(ok && out.contains("a silly name"), "{out}{err}");
    std::fs::remove_file(d.path().join("--latest")).unwrap();

    let (ok, _, err) = run(&["--plian", "PLAN.md"]);
    assert!(!ok);
    assert!(err.contains("did you mean --plain?"), "{err}");
    let (ok, _, err) = run(&["--verbose"]);
    assert!(
        !ok && !err.contains("did you mean"),
        "nothing is near: {err}"
    );

    let (ok, _, err) = run(&["PLAM.md"]);
    assert!(!ok);
    assert!(err.contains("did you mean PLAN.md?"), "{err}");
    let (ok, out, _) = run(&["PLAN.md:1"]);
    assert!(
        ok && out.contains("the older plan"),
        "a place still opens the file"
    );
}

/// The home screen's list must pick up a file written while it is up.
///
/// The unit tests cover the reconciliation ([`carrel::home::Home::begin_rescan`]
/// and friends); nothing but a real run covers the *timer* that fires it, which
/// is the half that was missing — the walk ran once at startup and never again,
/// so a new document needed a restart to appear (maintainer report, 2026-08-29).
#[test]
fn a_file_created_while_the_home_screen_is_up_appears_on_it() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("already-here.md"), "# Already\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cfg = d.path().join("cfg");
    let state = d.path().join("state");
    // The same subshell that eventually types Ctrl-C writes the file first, a
    // beat after the startup walk has finished — so the only thing that can
    // put it on screen is a later walk.
    let cmd = format!(
        "( sleep 2; : > written-later.md; sleep 3; printf '\\003' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' XDG_CACHE_HOME='{}' HOME='{}' \
         timeout 60 script -qec 'stty rows 20 cols 76; {bin}' '{}' >/dev/null 2>&1",
        cfg.display(),
        state.display(),
        d.path().join("cache").display(),
        d.path().display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);

    assert!(
        raw.contains("already-here"),
        "the startup walk found the file that was there"
    );
    assert!(
        raw.contains("written-later"),
        "a file created while the list was up must arrive without a restart"
    );
    assert!(raw.contains("\x1b[?1049l"), "and it exits cleanly");
}

#[test]
fn the_reader_wears_the_desktop_palette_and_follows_it_when_it_changes() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Heading\n\nbody\n").unwrap();

    // A desktop palette in the scratch state dir. `XDG_STATE_HOME` is what
    // the harness already redirects, so this can never see — or disturb —
    // the real one.
    let theme_dir = d.path().join("state/omarchy/current/theme");
    std::fs::create_dir_all(&theme_dir).unwrap();
    let colors = theme_dir.join("colors.toml");
    std::fs::write(
        &colors,
        "background = \"#0e091d\"\nforeground = \"#dc8f7c\"\naccent = \"#6e6080\"\n",
    )
    .unwrap();
    // What `omarchy theme set` will look like from in here.
    std::fs::write(
        d.path().join("next.toml"),
        "background = \"#102030\"\nforeground = \"#e0e0e0\"\naccent = \"#40c0a0\"\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    let cfg = d.path().join("cfg");
    let state = d.path().join("state");
    // The subshell swaps the palette a beat after the reader is up, then
    // gives the once-a-second poll time to notice before quitting.
    let cmd = format!(
        "( sleep 2; cp next.toml '{}'; sleep 3; printf 'q' ) | \
         XDG_CONFIG_HOME='{}' XDG_STATE_HOME='{}' \
         script -qec 'stty rows 20 cols 76; {bin} doc.md' '{}' >/dev/null 2>&1",
        colors.display(),
        cfg.display(),
        state.display(),
        out.display(),
    );
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let raw = captured(&out);

    // No `theme` in the (scratch, empty) config, so the desktop's palette is
    // what a fresh reader opens wearing.
    assert!(
        raw.contains("48;2;14;9;29"),
        "the page takes the desktop's background (#0e091d)"
    );
    assert!(
        raw.contains("38;2;110;96;128"),
        "and the heading its accent (#6e6080)"
    );
    assert!(
        !raw.contains("38;2;122;168;116"),
        "carrel's house green must not be painted over a desktop that never \
         asked for it"
    );

    // And it followed the swap without a restart.
    assert!(
        raw.contains("48;2;16;32;48"),
        "the new background (#102030) arrived while the reader was up"
    );
    assert!(
        raw.contains("38;2;64;192;160"),
        "and the new accent (#40c0a0) with it"
    );
    assert!(raw.contains("\x1b[?1049l"), "and it exits cleanly");
}

// --- CLI surface (2026-08-15) ---

#[test]
fn version_flag_prints_the_version_and_exits_zero() {
    for flag in ["--version", "-V"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_carrel"))
            .arg(flag)
            .output()
            .expect("run carrel");
        assert!(
            out.status.success(),
            "{flag} must exit 0, got {:?}",
            out.status
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains(env!("CARGO_PKG_VERSION")),
            "{flag} prints the version, got {text:?}"
        );
    }
}

/// The man page names every reader key by hand, so it rots the same way the
/// flags would.
///
/// **The flag guard below did not cover this**, and four keys — `F`, `y`,
/// `] [` and `L` — reached a release undocumented before anyone noticed
/// (2026-08-21). The help overlay had them, because a compile-time exhaustive
/// match forces that; the man page has no such compiler.
#[test]
fn the_man_page_documents_every_key_the_help_overlay_does() {
    // Nothing is exempt any more: `.SS Mouse` names drag, click, double-click,
    // triple-click, wheel, the scrollbar and the lamp, so every reader row has
    // a real entry. A NEW gesture goes in the man page or it fails here.
    // Prose, not keys. These two rows explain that copying goes out as an
    // OSC 52 sequence the terminal may simply drop — there is nothing to
    // press, so there is no `.B` entry to find. The man page carries the
    // same explanation in its CLIPBOARD section.
    const NOT_IN_MAN: &[&str] = &["how it works", "if nothing pastes"];

    let man = std::fs::read_to_string("../../contrib/carrel.1").expect("man page");
    // Section headers (`§`) are grouping, and prose rows like "double-click"
    // are gestures, not keys — the same exemption the honesty test makes.
    // Keys appear as `.B x` or, for a row of them, `.BR j ", " k ", " …`.
    // Strip roff and collect every token either macro names.
    let mut named: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for line in man.lines() {
        let Some(rest) = line
            .strip_prefix(".B ")
            .or_else(|| line.strip_prefix(".BR "))
        else {
            continue;
        };
        // The `", "` runs separate keys inside one .BR line; a lone quote is
        // now also a key (`"` lists bookmarks), so only the separator form
        // may be eaten.
        //
        // `"` has to be written `\(dq` in the man page: troff reads a bare
        // one as the start of a quoted argument and renders the tag column
        // EMPTY, which is what it did until 2026-09-01. Undo the escape
        // before the generic backslash strip, or the key vanishes here too
        // and this test demands the broken spelling back.
        let cleaned = rest
            .replace("\\(dq", "\"")
            .replace("\\-", "-")
            .replace('\\', "")
            .replace("\", \"", " ");
        for tok in cleaned.split([' ', ',']) {
            let t = tok.trim();
            if !t.is_empty() {
                named.insert(t.to_string());
            }
        }
        named.insert(cleaned.trim().to_string());
    }

    let mut missing: Vec<&str> = Vec::new();
    for (key, _, _) in carrel::keymap::READER_HELP {
        if *key == "§" || NOT_IN_MAN.contains(key) {
            continue;
        }
        // A row like "gg G Home End" is documented if any of its keys is.
        if key.split_whitespace().any(|k| named.contains(k)) || named.contains(*key) {
            continue;
        }
        missing.push(key);
    }
    assert!(
        missing.is_empty(),
        "contrib/carrel.1 documents no entry for: {missing:?}"
    );

    // …and it must be spelled so that it RENDERS. A tag line of exactly `.B "`
    // is read by troff as an empty quoted argument: the description paints
    // with no key beside it, which is how the bookmark-list key was invisible
    // in the man page while passing the loop above.
    assert!(
        !man.lines().any(|l| l.trim_end() == r#".B ""#),
        r#"contrib/carrel.1 has a bare `.B "` — troff renders that tag empty; write `.B \(dq`"#
    );

    // The same class of failure once removed: `\(xx` names exactly TWO
    // characters, so `\(u25b8` is read as `\(u2` — undefined — followed by
    // the literal text `5b8`. The fold markers printed as "5b8/5be" in every
    // rendered man page from the day they were documented until 2026-09-03,
    // and nothing said so: groff warns once per undefined name and `man`
    // hides warnings by default. A Unicode codepoint needs the bracket form.
    let bad: Vec<&str> = man
        .lines()
        .filter(|l| {
            l.match_indices(r"\(u").any(|(i, _)| {
                l[i + 3..]
                    .chars()
                    .take(3)
                    .filter(char::is_ascii_hexdigit)
                    .count()
                    >= 3
            })
        })
        .collect();
    assert!(
        bad.is_empty(),
        r"contrib/carrel.1 spells a codepoint `\(uXXXX`, which troff reads as `\(u2` plus text. Use `\[uXXXX]`: {bad:?}"
    );
}

/// The completions and the man page name every flag by hand. If a flag is
/// added to USAGE and not to them they rot silently, so assert the sets match.
#[test]
fn completions_and_man_page_cover_every_flag_in_usage() {
    let main_rs = std::fs::read_to_string("src/main.rs").expect("main.rs");
    let usage = main_rs
        .split("const USAGE: &str = \"\\\n")
        .nth(1)
        .and_then(|s| s.split("\";").next())
        .expect("USAGE literal");
    let flags: std::collections::BTreeSet<String> = usage
        .split_whitespace()
        .filter(|w| w.starts_with("--") && w.len() > 2)
        .map(|w| {
            w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .to_string()
        })
        .collect();
    assert!(
        flags.contains("--version") && flags.contains("--plain") && flags.contains("--help"),
        "the scraper found the real flag set, got {flags:?}"
    );
    for shell in ["bash", "zsh", "fish"] {
        let path = format!("../../contrib/completions/carrel.{shell}");
        let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        for flag in &flags {
            // fish declares long options bare: `complete -l help`, no dashes.
            let bare = flag.trim_start_matches('-');
            let found = if shell == "fish" {
                src.contains(&format!("-l {bare}"))
            } else {
                src.contains(flag)
            };
            assert!(found, "{shell} completion is missing {flag}");
        }
    }
    let man = std::fs::read_to_string("../../contrib/carrel.1").expect("man page");
    for flag in &flags {
        // roff escapes the leading dashes as `\-\-`.
        let escaped = flag.replace('-', "\\-");
        assert!(
            man.contains(flag) || man.contains(&escaped),
            "man page is missing {flag}"
        );
    }
}

/// The whole conformance corpus through a real terminal.
///
/// The unit tests reach the renderer directly; this proves the binary can
/// open a document containing every construct at once — frontmatter, tables,
/// alerts, math art, wikilinks — and still leave the alternate screen. A
/// stuck terminal is the worst bug a TUI can ship.
#[test]
fn the_conformance_corpus_survives_a_pty_round_trip() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::copy(
        "tests/corpus/conformance.md",
        d.path().join("conformance.md"),
    )
    .expect("copy corpus");

    let raw = pty_run("conformance.md", "q", d.path());

    assert!(
        raw.contains("\x1b[?1049h"),
        "must ENTER the alternate screen"
    );
    assert!(
        raw.contains("\x1b[?1049l"),
        "must LEAVE the alternate screen"
    );
    assert!(
        raw.contains("Conformance"),
        "the corpus must actually paint"
    );
    assert!(
        raw.contains('╭'),
        "the frontmatter card paints on the first screen"
    );
}

/// Right-click opens a context menu, and a left-click on one of its rows
/// acts — through the real event loop, in a real pty, with SGR mouse
/// reports on the wire rather than synthetic `Action`s.
///
/// The wave-B spec said mouse input was not scriptable end to end. It is:
/// `ESC[<B;COL;ROWM` presses and `…m` releases, with `B` = 0 for the left
/// button and 2 for the right, at 1-based coordinates.
/// A drag released OFF the text still copies what it passed over. The real
/// event loop is the only place the press, the drag and the release meet, so
/// this proves the whole path: the release lands on the blank gap row under
/// the paragraph, where no character is, and the OSC 52 payload is the
/// paragraph. It used to be no payload at all.
#[test]
fn a_drag_released_on_a_blank_row_still_copies_the_text_it_crossed() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("doc.md"),
        "# Head\n\nalpha beta gamma\n\nsecond para\n",
    )
    .unwrap();
    // 1-based: the paragraph is row 5 from column 3; row 6 is the gap.
    // Press on "a", drag (button 0 + motion = 32) onto the gap, release.
    let cap = pty_run(
        "doc.md",
        r"\033[<0;3;5M\033[<32;40;6M\033[<0;40;6mq",
        d.path(),
    );
    // base64("alpha beta gamma")
    assert!(
        cap.contains("YWxwaGEgYmV0YSBnYW1tYQ=="),
        "the paragraph reached the clipboard"
    );
}

/// Every OSC 52 payload in `raw`, decoded.
fn osc52_payloads(raw: &str) -> Vec<String> {
    fn val(c: u8) -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    }
    raw.split("\x1b]52;c;")
        .skip(1)
        .map(|rest| {
            let b64 = rest.split(['\x07', '\x1b']).next().unwrap_or("");
            let (mut bits, mut n, mut out) = (0u32, 0, Vec::new());
            for v in b64.bytes().filter_map(val) {
                bits = (bits << 6) | v;
                n += 6;
                if n >= 8 {
                    n -= 8;
                    out.push((bits >> n) as u8);
                    bits &= (1 << n) - 1;
                }
            }
            String::from_utf8_lossy(&out).into_owned()
        })
        .collect()
}

/// **A drag held still on the status row keeps scrolling**, and the
/// selection grows with it. Crossterm reports a drag only when the pointer
/// moves, so the hand held below the text used to select only what was on
/// screen at the press: nothing longer than a screen could be copied.
#[test]
fn a_drag_held_on_the_status_row_scrolls_and_copies_what_was_off_screen() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    // No heading, so no breadcrumb band: the text starts on row 2 (1-based)
    // at column 3, and the 20-row pty shows doc rows 0..17 — para00 through
    // para08. Everything from para09 on starts off screen.
    let body = (0..40).fold(String::new(), |mut s, i| {
        let _ = write!(s, "para{i:02} words\n\n");
        s
    });
    std::fs::write(d.path().join("doc.md"), body).unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    let out = d.path().join("pty-capture");
    // Wait (bounded) for the first paint before pressing, and for the copy
    // before quitting, so a loaded machine slows the test rather than
    // failing it. Press on "para00" (row 2), drag onto the status row
    // (row 19), send NOTHING for a second and a half, release there.
    let cmd = format!(
        "( i=0; while [ $i -lt 150 ] && ! grep -qF 'para00' '{out}' 2>/dev/null; do \
             sleep 0.1; i=$((i+1)); done; sleep 0.3; \
           printf '\\033[<0;3;2M\\033[<32;10;19M'; sleep 1.5; \
           printf '\\033[<0;10;19m'; i=0; \
           while [ $i -lt 150 ] && ! grep -qF ']52;' '{out}' 2>/dev/null; do \
             sleep 0.1; i=$((i+1)); done; \
           printf 'q' ) | \
         XDG_CONFIG_HOME='{dir}/cfg' XDG_STATE_HOME='{dir}/state' XDG_CACHE_HOME='{dir}/cache' \
         HOME='{dir}' timeout 90 script -fqec 'stty rows 20 cols 76; {bin} doc.md' '{out}' \
         >/dev/null 2>&1",
        out = out.display(),
        dir = d.path().display(),
    );
    let status = Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(d.path())
        .status()
        .expect("sh must run");
    assert!(status.success(), "the binary must exit cleanly");
    let payloads = osc52_payloads(&captured(&out));
    let copied = payloads.last().expect("the release copied something");
    assert!(copied.starts_with("para00"), "{copied:?}");
    // Four ticks bring para10 on screen; a second and a half is thirty.
    assert!(
        copied.contains("para10"),
        "the held drag scrolled and selected text that was off screen: {copied:?}"
    );
}

#[test]
fn a_right_click_opens_a_menu_and_a_click_on_a_row_acts() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("doc.md"),
        "# The heading\n\nSome prose to right-click on.\n",
    )
    .unwrap();

    // Row 3 (1-based) is the heading; a right-click there offers folding.
    // Press and release, then `q` to close the menu and `q` again to leave:
    // `q` closes an open menu, exactly as it closes every other pane.
    let cap = pty_run("doc.md", r"\033[<2;8;3M\033[<2;8;3mqq", d.path());
    assert!(
        cap.contains("Collapse this section"),
        "a right-click on a heading offers to collapse it"
    );
    assert!(
        cap.contains("Search"),
        "and the tail every context menu ends with"
    );

    // The box drops one row below the pointer, so its TOP BORDER is row 4
    // and its first item is row 5 — an off-by-one here is a click on the
    // border, which the menu absorbs and nothing happens. Clicking the row
    // folds the section: the body goes behind the marker.
    let cap = pty_run(
        "doc.md",
        r"\033[<2;8;3M\033[<2;8;3m\033[<0;12;5M\033[<0;12;5mq",
        d.path(),
    );
    assert!(
        cap.contains('\u{25b8}'),
        "the row acted: the section is folded, marker and all"
    );

    // The control, because a fold marker appearing proves nothing on its
    // own: the SAME click with no menu under it must fold nothing. (It does
    // land on prose, so it starts a selection — which is the right answer
    // for a click on the document.)
    //
    // In a folder of its own: a document reopens with the sections it was
    // left with, so in `d` the heading is collapsed before anything is
    // clicked — which is the run above, remembered.
    let fresh = tempfile::tempdir().unwrap();
    std::fs::copy(d.path().join("doc.md"), fresh.path().join("doc.md")).unwrap();
    let cap = pty_run("doc.md", r"\033[<0;12;5M\033[<0;12;5mq", fresh.path());
    assert!(
        !cap.contains('\u{25b8}'),
        "without the menu that click folds nothing"
    );
    // And the remembering itself, end to end: nothing pressed but `q`.
    let cap = pty_run("doc.md", "q", d.path());
    assert!(
        cap.contains('\u{25b8}'),
        "the section collapsed two runs ago is still collapsed"
    );
}

/// The `≡` on the status row opens the global menu with a plain left click
/// — the affordance the whole design leans on for discoverability.
#[test]
fn the_launcher_opens_the_global_menu_with_a_left_click() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Head\n\nbody\n").unwrap();
    // 76 columns, so the launcher is the 76th (1-based); the status row is
    // row 19 of 20, with the hint footer on row 20.
    let cap = pty_run("doc.md", r"\033[<0;76;19M\033[<0;76;19mqq", d.path());
    assert!(cap.contains('\u{2261}'), "the launcher is painted");
    assert!(
        cap.contains("Document info"),
        "and clicking it opens the global menu"
    );
    assert!(cap.contains("Quit"), "which reaches the way out");
}

/// Hover reaches the real terminal: a motion report over a footer button
/// repaints that button, and the same report over blank chrome repaints
/// nothing.
///
/// `ESC[<35;col;rowM` is motion with no button held — the report
/// `EnableMouseCapture`'s `?1003h` asks for and carrel discarded until now.
#[test]
fn a_motion_report_lights_the_button_under_the_pointer() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    // TWO scratch dirs, not one: the first run to finish writes a reading
    // position, and the second would then be a different app — no first-run
    // footer line, a resumed position — which is a difference this test did
    // not mean to measure.
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for d in [&a, &b] {
        std::fs::write(d.path().join("doc.md"), "# Head\n\nbody\n").unwrap();
    }

    // The `≡` at the end of the status row (76x20: last column, row 19).
    // Deliberately NOT a footer hint: on a first run the footer shows the
    // invitation, whose rows name no key and are therefore not buttons —
    // which is what this test was pointing at, and why it found nothing.
    let moved = pty_run("doc.md", r"\033[<35;76;19Mq", a.path());
    let still = pty_run("doc.md", "q", b.path());
    // The underline IS the repaint: hover is the only thing in carrel that
    // paints one outside a link's own text, and the still run proves the
    // document alone emits none.
    assert!(
        moved.contains("\u{1b}[4m") || moved.contains(";4m"),
        "a motion report over a footer button must paint an underline"
    );
    assert!(
        !still.contains("\u{1b}[4m") && !still.contains(";4m"),
        "and a run with no pointer motion paints none"
    );
}

/// A link must keep the theme's colour after the OSC 8 pass has repainted it.
///
/// The pass hard-coded carrel's own amber, so ratatui painted every link in
/// the palette's link colour and the pass immediately painted it back in
/// amber — wrong in 15 of the 17 palettes, on every visible link, since OSC
/// 8 shipped. No frame test could see it: the ratatui buffer was always
/// right, and the corruption was added by a pass that runs after the draw.
#[test]
fn the_hyperlink_pass_repaints_links_in_the_themes_own_colour() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("doc.md"), "# Head\n\na [link](other.md)\n").unwrap();
    // The target has to exist: a link that leads nowhere is painted as one,
    // dim and struck through, and is not handed to the terminal at all.
    std::fs::write(d.path().join("other.md"), "# Other\n").unwrap();
    std::fs::create_dir_all(d.path().join("cfg/carrel")).unwrap();
    std::fs::write(d.path().join("cfg/carrel/config"), "theme = gruvbox-dark\n").unwrap();

    let cap = pty_run("doc.md", "q", d.path());
    // gruvbox-dark's link colour, and carrel's amber.
    assert!(
        cap.contains("38;2;131;165;152"),
        "the link is painted in the theme's colour"
    );
    assert!(
        !cap.contains("224;160;68"),
        "and nothing repaints it in carrel's amber afterwards"
    );
}

/// Build `docs/today/current/file.md` under `dir`, with a sibling one level
/// up so a successful move is visible in the listing.
fn nested_tree(dir: &Path) {
    std::fs::create_dir_all(dir.join("docs/today/current")).unwrap();
    std::fs::write(dir.join("docs/today/current/file.md"), "# A\n\nbody\n").unwrap();
    std::fs::write(dir.join("docs/today/other.md"), "# B\n\nbody\n").unwrap();
}

/// The path row navigates: clicking a segment goes there, and the `↑` goes
/// up one. Both assert on a file that is only listed from the new root, so
/// a stale frame in the byte stream cannot pass for a move.
#[test]
fn the_path_row_walks_the_directory_tree() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    // 76x20 puts the path row on row 8: ` ↑  ~ / docs / today / current`,
    // with `docs` at columns 9-12 and the arrow at column 2.
    let a = tempfile::tempdir().unwrap();
    nested_tree(a.path());
    let cap = pty_run_until(
        "docs/today/current",
        r"\033[<0;10;8M\033[<0;10;8m",
        "today/other.md",
        "q",
        a.path(),
    );
    assert!(
        cap.contains("today/other.md"),
        "clicking `docs` must list what is under docs"
    );

    let b = tempfile::tempdir().unwrap();
    nested_tree(b.path());
    let cap = pty_run_until(
        "docs/today/current",
        r"\033[<0;2;8M\033[<0;2;8m",
        "other.md",
        "q",
        b.path(),
    );
    assert!(
        cap.contains("other.md"),
        "the ↑ must go up one, where other.md lives"
    );

    // The control: without the click, neither file is reachable.
    let c = tempfile::tempdir().unwrap();
    nested_tree(c.path());
    let cap = pty_run("docs/today/current", "q", c.path());
    assert!(
        !cap.contains("other.md"),
        "other.md is not under the starting directory"
    );
}

/// A `#tag` in a heading is a button for the tags page, not a click on the
/// heading: the tag's target wins over click-to-fold. Reported once as
/// collapsing the heading; guarded end to end, where the press is routed.
#[test]
fn a_tag_in_a_heading_opens_the_tags_page_instead_of_collapsing_it() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let write = |dir: &Path| {
        std::fs::write(
            dir.join("h.md"),
            "# Plans for #roadmap work\n\nBody under the heading.\n",
        )
        .unwrap();
    };
    // 76x20 with the heading bar: the heading is row 3, `#roadmap` from
    // column 13.
    let a = tempfile::tempdir().unwrap();
    write(a.path());
    let cap = pty_run_until(
        "h.md",
        r"\033[<0;14;3M\033[<0;14;3m",
        "Most used first",
        "q",
        a.path(),
    );
    assert!(cap.contains("Most used first"), "the tags page opens");

    // The control: a click on the heading's words collapses it, and opens
    // no tags page — so the tag's cell, not the row, is what decided.
    let b = tempfile::tempdir().unwrap();
    write(b.path());
    let cap = pty_run_until(
        "h.md",
        r"\033[<0;4;3M\033[<0;4;3m",
        "\u{2026}",
        "q",
        b.path(),
    );
    assert!(
        !cap.contains("Most used first"),
        "a click on the words folds"
    );
    assert!(cap.contains('\u{2026}'), "the collapsed heading says so");
}

/// The `⌂` on the reader's status row opens the file list — including from a
/// document opened directly, where `q` quits instead.
#[test]
fn the_home_icon_leaves_the_reader_for_the_file_list() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    nested_tree(d.path());
    // 76x20 with the hint row: the status row is row 19, the ⌂ column 1.
    let cap = pty_run(
        "docs/today/current/file.md",
        r"\033[<0;1;19M\033[<0;1;19mq",
        d.path(),
    );
    assert!(cap.contains('\u{2302}'), "the icon is painted");
    assert!(
        cap.contains("a quiet place to read your markdown"),
        "clicking it lands on the home screen, which a direct open never shows"
    );

    // The control: `q` alone quits a directly-opened document, as a pager
    // should — the icon is a different intent, not a rename of that one.
    let e = tempfile::tempdir().unwrap();
    nested_tree(e.path());
    let cap = pty_run("docs/today/current/file.md", "q", e.path());
    assert!(
        !cap.contains("a quiet place to read your markdown"),
        "q still quits rather than opening the home screen"
    );
}

#[test]
fn live_resize_preserves_search_selection_notes_and_menu_input() {
    // The resize driver is Python. A packaging build root may not have it —
    // COPR's did not, and the 2026.10.8 build failed `%check` on this test
    // alone — so skip loudly, like the `script` tests do, rather than fail.
    if !Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("SKIP: python3 not available — live resize pty smoke not run");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/resize_pty.py");
    for mode in ["--reader", "--home"] {
        let scratch = tempfile::tempdir().unwrap();
        let output = Command::new("timeout")
            .args(["40", "python3"])
            .arg(&script)
            .arg(env!("CARGO_BIN_EXE_carrel"))
            .arg(scratch.path())
            .arg(mode)
            .output()
            .expect("the PTY resize test requires timeout and python3");
        assert!(
            output.status.success(),
            "{mode}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// A footnote longer than its box, read on by KEY, end to end: a click on
/// the `[^n]` mark opens the box, `j` scrolls the footnote inside it, and
/// the paragraph that was below the box's last row is painted. The
/// controls: the same click with no key never paints that paragraph, and
/// the same `j` with no box open scrolls the page and never paints it
/// either — so it is the box that moved, and the key that moved it.
///
/// The footnote is twenty one-line paragraphs, each its own row with a
/// blank between, so the box (twelve rows) opens on the first six and a
/// step of one row lands on the second and brings the seventh in. The
/// definition sits after forty filler paragraphs, far below the 20-row
/// window, so the only way the seventh can reach the screen is through the
/// box.
///
/// The seventh is `QQQQQQ` and no other row holds a `Q`: ratatui writes
/// only the cells that changed, and rows that share a prefix (`Para06`
/// replacing `Para05`) reach the pty as one rewritten digit — the first
/// draft of this test looked for `Para06` and could never have found it.
#[test]
fn a_scroll_key_reads_on_in_a_long_footnote_box() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let note = [
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "QQQQQQ", "hotel", "india",
        "juliet", "kilo", "lima", "mike", "november", "oscar", "papa", "uniform", "romeo",
        "sierra", "tango",
    ]
    .join("\n\n    ");
    let filler = (0..40)
        .map(|i| format!("Filler paragraph {i}.\n\n"))
        .collect::<Vec<_>>()
        .concat();
    let src = format!("Body[^n] text.\n\n{filler}[^n]: {note}\n");
    let run = |keys: &str| {
        // A folder each: a run that quits writes a reading position, and
        // the next would open somewhere else.
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("doc.md"), &src).unwrap();
        pty_run("doc.md", keys, d.path())
    };
    // The mark is on the first text row; a click on its `[`.
    // `Q` quits with the box still open; `q` would only close the box now.
    let click = r"\033[<0;7;2M\033[<0;7;2m";

    let opened = run(&format!("{click}Q"));
    assert!(
        opened.contains("alpha") && opened.contains("foxtrot"),
        "the click opens the box on the footnote's first rows"
    );
    assert!(
        opened.contains("more") && opened.contains("footnote"),
        "and the box says there is more, and the footer whose keys these are"
    );
    assert!(
        !opened.contains("QQQQQQ"),
        "the control: the box alone never shows the row below it"
    );

    let scrolled = run(&format!("{click}jQ"));
    assert!(
        scrolled.contains("QQQQQQ"),
        "`j` over the box scrolls the footnote: the next paragraph is painted"
    );

    let page = run("jq");
    assert!(
        !page.contains("alpha") && !page.contains("QQQQQQ"),
        "the control: `j` with no box open scrolls the page and shows no footnote"
    );
}

#[test]
fn an_empty_file_accepts_reader_keys_and_exits_cleanly() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("empty.md"), "").unwrap();
    let cap = pty_run("empty.md", "\\rm%%zazMzR\\t\\rq", dir.path());
    assert!(
        cap.contains("\x1b[?1049h"),
        "the reader must enter its screen"
    );
    assert!(
        cap.contains("\x1b[?1049l"),
        "the reader must restore the terminal"
    );
}

#[test]
fn following_a_file_shows_text_appended_by_another_process() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("live.md");
    let original = "Earlier paragraph.\n\n".repeat(80);
    std::fs::write(&file, &original).unwrap();
    let cap = std::thread::scope(|scope| {
        scope.spawn(|| {
            // Append only after F has acted on the original document. A
            // fixed delay could write before a slow startup read the file,
            // and then pass without exercising the watcher at all.
            let capture = dir.path().join("pty-capture");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            while !captured(&capture).contains("keeping") {
                assert!(std::time::Instant::now() < deadline, "F never took effect");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            // More than one screen: merely retaining the old last page
            // must not accidentally reveal the marker and pass this check.
            let appended = "New paragraph.\n\n".repeat(40);
            std::fs::write(&file, format!("{original}{appended}ZZZZTAILMARKER\n")).unwrap();
        });
        pty_run_until("live.md", "F", "ZZZZTAILMARKER", "q", dir.path())
    });
    assert!(
        cap.contains("ZZZZTAILMARKER"),
        "following must paint the new end: {cap:?}"
    );
    assert!(cap.contains("\x1b[?1049l"), "terminal restored");
}

#[test]
fn malformed_piped_bytes_remain_readable_and_the_terminal_is_restored() {
    if !Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("SKIP: python3 not available — malformed stream PTY smoke not run");
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/stream_pty.py");
    let output = Command::new("timeout")
        .args(["30", "python3"])
        .arg(script)
        .arg(env!("CARGO_BIN_EXE_carrel"))
        .arg(scratch.path())
        .output()
        .expect("the stream PTY test requires timeout and python3");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn home_keeps_the_session_from_file_tutorial_and_pipe_entry_points() {
    if !Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("SKIP: python3 not available — session PTY smoke not run");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/session_pty.py");
    for mode in ["file", "tutorial", "pipe"] {
        let scratch = tempfile::tempdir().unwrap();
        let output = Command::new("timeout")
            .args(["45", "python3"])
            .arg(&script)
            .arg(env!("CARGO_BIN_EXE_carrel"))
            .arg(scratch.path())
            .arg(mode)
            .output()
            .expect("the session PTY test requires timeout and python3");
        assert!(
            output.status.success(),
            "{mode}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// An image outside the folder is refused until the reader asks for it:
/// Enter on it opens the lightbox, which asks; the second Enter shows it.
/// The pixels' own colour is the evidence it was decoded and painted.
#[test]
fn a_second_enter_shows_an_image_from_outside_the_folder() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(d.path().join("out")).unwrap();
    image::RgbImage::from_pixel(64, 64, image::Rgb([201u8, 41, 43]))
        .save(d.path().join("out/y.png"))
        .unwrap();
    std::fs::write(lib.join("doc.md"), "![why](../out/y.png)\n").unwrap();
    let painted = |cap: &str| cap.contains("201;41;43");

    // The control: Enter opens the lightbox, which asks; `q` `q` leaves.
    let cap = pty_run_until("doc.md", "\\r", "Enter or [show]", "qq", &lib);
    assert!(cap.contains("click to show"), "the block is a button");
    assert!(cap.contains("Enter or [show]"), "the lightbox asks");
    assert!(!painted(&cap), "refused: never opened");

    // The second Enter shows it; then a beat for the decode, and leave.
    // (`then` is spliced into a single-quoted `printf`, so closing the
    // quote is how a pause goes between keys.)
    let cap = pty_run_until(
        "doc.md",
        "\\r",
        "Enter or [show]",
        "\\r'; sleep 2; printf 'qq",
        &lib,
    );
    assert!(painted(&cap), "consented: decoded and painted");
}

/// The alt text is the document's to choose, and a target fires on the
/// press: a press meant to start a selection on what reads as prose used
/// to consent before any file name was on screen (cold review, 2026-11-14).
/// The press opens the lightbox, which names the file; only its answer shows.
#[test]
fn a_press_on_prose_like_alt_text_names_the_file_and_opens_nothing() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(d.path().join("out")).unwrap();
    image::RgbImage::from_pixel(64, 64, image::Rgb([201u8, 41, 43]))
        .save(d.path().join("out/secret.png"))
        .unwrap();
    std::fs::write(
        lib.join("doc.md"),
        "# Notes\n\n![This paragraph reads like ordinary prose and wraps over several rows, \
         so a reader who presses on it to start selecting a sentence never sees a file name \
         before carrel opens a file from outside the folder](../out/secret.png)\n\nend\n",
    )
    .unwrap();
    let press = r"\033[<0;10;5M\033[<0;10;5m";
    let cap = pty_run_until("doc.md", press, "secret.png", "qq", &lib);
    assert!(cap.contains("secret.png"), "the press names the file");
    assert!(!cap.contains("201;41;43"), "and opens nothing");
    // The control: answering the question shows it.
    let cap = pty_run_until(
        "doc.md",
        press,
        "secret.png",
        "\\r'; sleep 2; printf 'qq",
        &lib,
    );
    assert!(cap.contains("201;41;43"), "the answer shows it");
}

fn backlink_pair(dir: &Path) {
    std::fs::write(dir.join("target.md"), "# Target\n\nbody\n").unwrap();
    std::fs::write(
        dir.join("other.md"),
        "# Other\n\nsee [zebracrossing](target.md) here\n",
    )
    .unwrap();
}

/// `L` from a document named bare on the command line. `Path::parent` of
/// `target.md` is `Some("")`, the walk was rooted at the empty path, and the
/// pane said "Nothing links to this document" beside a sibling that did.
#[test]
fn what_links_here_finds_a_sibling_of_a_file_named_bare() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    backlink_pair(dir.path());
    let cap = pty_run_until("target.md", "L", "found", r"\003", dir.path());
    assert!(
        cap.contains("zebracrossing"),
        "the sibling's linking line must be listed"
    );
}

/// `L` in a document opened from the file list. Only the reader's own loop
/// ran the query, so there the pane said `Looking…` for good.
#[test]
fn what_links_here_answers_in_a_document_opened_from_the_file_list() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    backlink_pair(dir.path());
    let cap = pty_run_until(".", r"itarget\rL", "found", r"\003", dir.path());
    assert!(
        cap.contains("zebracrossing"),
        "the sibling's linking line must be listed"
    );
}

/// Two real readers on one document, in two ptys, each setting a bookmark
/// and writing a note: both of each are on disk afterwards. The second to
/// save used to write only its own.
///
/// No step is timed. Each reader waits for a line of the other's screen:
/// A acts once B is up (so B has loaded the empty lists and holds them), B
/// acts once A's note is saved, and A quits once B's is — so each save
/// happens beside a reader whose own list does not have it.
#[test]
fn two_readers_on_one_document_keep_each_others_bookmarks_and_notes() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut src = String::from("# Shared\n");
    for i in 0..60 {
        let _ = write!(src, "\nParagraph number {i}.\n");
    }
    std::fs::write(dir.path().join("shared.md"), src).unwrap();
    let bin = env!("CARGO_BIN_EXE_carrel");
    // One word: the first paint moves the cursor over the text's spaces.
    let (up, saved) = ("Shared", "Notes saved");
    // Reader `me`: once both are up and `other` shows `after`, type `keys`;
    // once B's note is saved, quit.
    let run = |me: &str, other: &str, after: &str, keys: &str| {
        let d = dir.path().display();
        let wait = |text: &str, cap: &str| {
            format!(
                "i=0; while [ $i -lt 200 ] && ! grep -qF '{text}' '{d}/{cap}' 2>/dev/null; \
                 do sleep 0.1; i=$((i+1)); done"
            )
        };
        let cmd = format!(
            "( {}; {}; printf '{keys}'; {}; printf 'q' ) | \
             XDG_CONFIG_HOME='{d}/cfg' XDG_STATE_HOME='{d}/state' XDG_CACHE_HOME='{d}/cache' \
             HOME='{d}' \
             timeout 60 script -fqec 'stty rows 20 cols 76; {bin} shared.md' '{d}/{me}' \
             >/dev/null 2>&1",
            wait(up, me),
            wait(after, other),
            wait(saved, "cap-b"),
        );
        let status = Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .current_dir(dir.path())
            .status()
            .expect("sh must run");
        assert!(status.success(), "{me} must exit cleanly");
        captured(&dir.path().join(me))
    };
    let (a, b) = std::thread::scope(|scope| {
        // A: bookmark the top and note it. B: a page down, then the same.
        let a = scope.spawn(|| run("cap-a", "cap-b", up, "maA1\\r"));
        let b = run("cap-b", "cap-a", saved, " maB1\\r");
        (a.join().unwrap(), b)
    });
    assert!(a.contains("bookmark 1 of 1"), "{a:?}");
    assert!(b.contains("bookmark 2 of 2"), "B's save found A's: {b:?}");
    let state = dir.path().join("state/carrel");
    let marks = std::fs::read_to_string(state.join("bookmarks")).unwrap();
    let (_, list) = marks.trim_end().split_once('\t').unwrap();
    assert_eq!(marks.lines().count(), 1, "{marks:?}");
    // A place holds commas of its own; each one starts `s<byte>`.
    assert_eq!(list.split(",s").count(), 2, "{marks:?}");
    let notes: String = std::fs::read_dir(state.join("marginalia"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert!(
        notes.contains("\tA1\t") && notes.contains("\tB1\t"),
        "{notes:?}"
    );
}

/// A config or positions file carrel will not read (here: far too large to
/// be one) used to be skipped without a word: the reader opened on the
/// defaults, and a theme change read as if it had been kept.
#[test]
fn a_config_or_positions_file_that_is_not_read_is_said_once_at_startup() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let huge = |path: &Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::File::create(path)
            .unwrap()
            .set_len(300 * 1024 * 1024)
            .unwrap();
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# Title\n\nBody text.\n").unwrap();
    huge(&dir.path().join("cfg/carrel/config"));
    let cap = pty_run_until("a.md", "", "config", "T'; sleep 1; printf 'q", dir.path());
    assert!(
        cap.contains("could not read the config"),
        "the reader is told at startup: {cap:?}"
    );
    assert!(cap.contains("not saved"), "and `T` says so too: {cap:?}");
    // The file list says it as well, and for the positions file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# Title\n\nBody text.\n").unwrap();
    huge(&dir.path().join("state/carrel/positions"));
    let cap = pty_run_until(".", "", "positions", "q", dir.path());
    assert!(
        cap.contains("could not read the saved reading positions"),
        "{cap:?}"
    );
    // The control: nothing is said when both read.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# Title\n\nBody text.\n").unwrap();
    let cap = pty_run("a.md", "q", dir.path());
    assert!(!cap.contains("could not read"), "{cap:?}");
}

/// The parameters of every SGR sequence in the run of them directly before
/// `word` in a capture: ratatui writes a cell's modifiers and its colors as
/// separate sequences.
fn sgr_before(cap: &str, word: &str) -> Vec<String> {
    let at = cap
        .find(word)
        .unwrap_or_else(|| panic!("{word} is on screen"));
    let mut head = &cap[..at];
    let mut out = Vec::new();
    while let Some(body) = head.strip_suffix('m')
        && let Some(start) = body.rfind("\x1b[")
        && body[start + 2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b';')
    {
        out.extend(body[start + 2..].split(';').map(str::to_string));
        head = &body[..start];
    }
    out
}

/// A link to a file that is not there is struck through — also in a
/// document named bare on the command line, whose folder is the empty path:
/// that resolved to nothing, every target looked "outside the folder", and
/// none was judged. The same file opened from the list was judged.
#[test]
fn a_dead_link_is_struck_in_a_file_named_bare() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("here.md"), "# Here\n").unwrap();
    std::fs::write(
        dir.path().join("d.md"),
        "A [gonelink](gone.md) and a [livelink](here.md).\n",
    )
    .unwrap();
    let cap = pty_run_until("d.md", "", "livelink", "q", dir.path());
    assert!(
        sgr_before(&cap, "gonelink").iter().any(|p| p == "9"),
        "the dead link is struck: {:?}",
        sgr_before(&cap, "gonelink")
    );
    assert!(
        !sgr_before(&cap, "livelink").iter().any(|p| p == "9"),
        "the live one is not: {:?}",
        sgr_before(&cap, "livelink")
    );
}

/// `--render` to a terminal makes a local link a hyperlink to the file; to a
/// file or a pipe it does not. The address is the reader's absolute path —
/// home directory, folder layout — and redirected output is what gets
/// pasted into an issue or mailed to someone. A link with a scheme is the
/// document's own and is a hyperlink either way.
#[test]
fn render_names_local_files_only_to_a_terminal() {
    if !script_available() {
        eprintln!("SKIP: `script`(1) not available — pty smoke not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("other.md"), "x\n").unwrap();
    std::fs::write(
        d.path().join("doc.md"),
        "[local](other.md) [[other]] [web](https://example.com/p)\n",
    )
    .unwrap();

    let on_a_terminal = pty_run("--render doc.md", "", d.path());
    assert!(
        on_a_terminal.contains("]8;;file:///") && on_a_terminal.contains("/other.md"),
        "a terminal gets the file: {on_a_terminal:?}"
    );
    assert!(on_a_terminal.contains("]8;;https://example.com/p"));

    let piped = Command::new(env!("CARGO_BIN_EXE_carrel"))
        .args(["--render", "doc.md"])
        .current_dir(d.path())
        .env("HOME", d.path())
        .env("XDG_CONFIG_HOME", d.path().join("cfg"))
        .env("XDG_STATE_HOME", d.path().join("state"))
        .env("XDG_CACHE_HOME", d.path().join("cache"))
        .env_remove("NO_COLOR")
        .output()
        .expect("carrel runs");
    let piped = String::from_utf8(piped.stdout).unwrap();
    assert!(
        !piped.contains("file://"),
        "no path leaves in a pipe: {piped:?}"
    );
    assert!(
        !piped.contains(d.path().to_str().unwrap()),
        "anywhere in it: {piped:?}"
    );
    assert!(
        piped.contains("]8;;https://example.com/p"),
        "the document's own address still does: {piped:?}"
    );
    assert!(
        piped.contains("local") && piped.contains("other"),
        "{piped:?}"
    );
}

/// An idle reader sends its hyperlinks once. The pass that wraps link text
/// in OSC 8 ran after every frame, and a frame is painted ten times a second
/// with nothing happening: a page of links cost tens of kilobytes a second
/// down an ssh connection, forever.
#[test]
fn an_idle_reader_does_not_resend_its_hyperlinks() {
    if !script_available() {
        eprintln!("skipping: script(1) not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("l.md"),
        "A [linkword](https://example.com/unique-target) here.\n",
    )
    .unwrap();
    // `pty_run` waits a second before its key: a second of idling.
    let cap = pty_run("l.md", "q", dir.path());
    let sent = cap.matches("example.com/unique-target").count();
    assert!(sent >= 1, "the link is a hyperlink");
    assert!(sent <= 3, "sent {sent} times in a second of idling");
}

/// Every test here that runs `script`(1) checks for it first. Distribution
/// build roots do not have it: Fedora ships it in `util-linux-script`, which
/// COPR's mock root lacks, and nix's sandbox has none. One test without the
/// check failed the 2026.11.24 COPR and nix builds on every chroot while
/// passing everywhere `script` is installed — here and on CI's runner.
#[test]
fn every_pty_test_skips_where_script_is_missing() {
    let src = std::fs::read_to_string("tests/pty.rs").expect("pty.rs");
    // Spelled in pieces so this test does not match itself.
    let uses = [concat!("pty_", "run"), concat!("script ", "-q")];
    let check = concat!("script_", "available()");
    let unguarded: Vec<&str> = src
        .split("#[test]")
        .skip(1)
        .filter(|body| uses.iter().any(|u| body.contains(u)) && !body.contains(check))
        .filter_map(|body| body.split("fn ").nth(1)?.split('(').next())
        .collect();
    assert!(
        unguarded.is_empty(),
        "these run `script` without checking for it: {unguarded:?}"
    );
}
