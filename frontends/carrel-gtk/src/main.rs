//! First desktop reading path: open a local file into a passive WebKit view.
use std::{
    io::{self, Read},
    path::Path,
};

use carrel_core::{Document, html};
use gtk4::{self as gtk, gio, glib, prelude::*};
use webkit6::{
    NavigationPolicyDecision, PolicyDecisionType, WebView,
    prelude::{PolicyDecisionExt, WebViewExt},
};

const PAGE: &str = r#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<style>:root{color-scheme:light dark}body{font:1.15rem/1.55 system-ui;margin:2rem auto;padding:0 1.5rem;max-width:65ch;overflow-wrap:anywhere}p{white-space:pre-line}pre{overflow:auto;font-size:.9em}</style>"#;

fn page(path: &Path) -> io::Result<String> {
    const MAX: u64 = 16 * 1024 * 1024;
    let (file, size) = carrel_state::state::open_regular(path)?;
    let too_large = || io::Error::other("the desktop reader opens documents up to 16 MiB");
    if size > MAX {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(too_large());
    }
    let (src, _) = carrel_state::text::decode_document(bytes)?;
    let body = html::fragment(&Document::parse(&src));
    Ok(format!(
        "{PAGE}{}",
        if body.is_empty() {
            "<p>This document is empty.</p>"
        } else {
            &body
        }
    ))
}

fn window(app: &gtk::Application, initial: Option<gio::File>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Carrel")
        .default_width(760)
        .default_height(680)
        .build();
    let open = gtk::Button::with_mnemonic("_Open…");
    let header = gtk::HeaderBar::new();
    header.pack_start(&open);
    window.set_titlebar(Some(&header));
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let status = gtk::Label::new(Some("Open a Markdown file to start reading."));
    status.set_wrap(true);
    let web = WebView::new();
    webkit6::prelude::WebViewExt::settings(&web)
        .unwrap()
        .set_enable_javascript(false);
    // The application loads every page as about:blank. A dropped URL must
    // not navigate the reading window away from that local document.
    web.connect_decide_policy(|_, decision, kind| {
        if kind == PolicyDecisionType::Response {
            return false;
        }
        let local_page = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(NavigationPolicyDecision::navigation_action)
            .and_then(|action| action.request())
            .and_then(|request| request.uri())
            .is_some_and(|uri| uri == "about:blank");
        if kind == PolicyDecisionType::NavigationAction && local_page {
            return false;
        }
        decision.ignore();
        true
    });
    web.set_vexpand(true);
    column.append(&status);
    column.append(&web);
    window.set_child(Some(&column));
    let load = glib::clone!(
        #[weak]
        window,
        #[weak]
        open,
        #[weak]
        status,
        #[weak]
        web,
        move |file: gio::File| {
            let Some(path) = file.path() else {
                status.set_label("Choose a file on this computer.");
                status.set_visible(true);
                return;
            };
            open.set_sensitive(false);
            status.set_visible(true);
            status.set_label("Opening document…");
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            glib::spawn_future_local(async move {
                match gio::spawn_blocking(move || page(&path)).await {
                    Ok(Ok(content)) => {
                        window.set_title(Some(&format!("{name} — Carrel")));
                        web.load_html(&content, None);
                        status.set_visible(false);
                    }
                    Ok(Err(e)) => status.set_label(&format!(
                        "Could not open {name} ({e}). Choose another file."
                    )),
                    Err(_) => status.set_label("Opening the document failed. Choose another file."),
                }
                open.set_sensitive(true);
            });
        }
    );
    if let Some(file) = initial {
        load(file);
    }
    open.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        status,
        move |_| {
            let load = load.clone();
            gtk::FileDialog::builder()
                .title("Open a Markdown file")
                .build()
                .open(Some(&window), gio::Cancellable::NONE, move |result| {
                    match result {
                        Ok(file) => load(file),
                        Err(error) if error.matches(gtk::DialogError::Dismissed) || error.matches(gtk::DialogError::Cancelled) => (),
                        Err(error) => {
                            status.set_label(&format!("Could not open the file chooser ({error}). Open a file from the command line."));
                            status.set_visible(true);
                        }
                    }
                });
        }
    ));
    window.present();
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.carrel.Reader")
        .flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| window(app, None));
    app.connect_open(|app, files, _| {
        for file in files {
            window(app, Some(file.clone()));
        }
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_binary_and_oversized_files_have_distinct_results() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.md");
        std::fs::write(&path, "").unwrap();
        assert!(page(&path).unwrap().contains("This document is empty."));
        std::fs::write(&path, [0, 1]).unwrap();
        assert_eq!(page(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::File::create(&path)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        assert!(page(&path).unwrap_err().to_string().contains("16 MiB"));
        assert!(page(dir.path()).is_err());
    }
}
