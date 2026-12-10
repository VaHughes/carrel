//! One ordered writer for every window sharing the positions file.
use super::{Reader, debug, reading};
use carrel_core::{DocByte, Document};
use gtk4::{gio, glib, prelude::*};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
};

#[derive(Clone)]
pub struct Snapshot {
    pub path: PathBuf,
    pub doc: Arc<Document>,
    pub top: u32,
    pub permille: u16,
    pub words: u32,
}

impl Snapshot {
    pub fn place(&self) -> Option<carrel_state::state::Place> {
        (self.top > 0).then(|| carrel_state::state::Place::kept(&self.doc, DocByte(self.top)))
    }

    fn write(self) -> io::Result<()> {
        let dir = carrel_state::state::state_dir()
            .ok_or_else(|| io::Error::other("no state directory is available"))?;
        let place = self.place();
        carrel_state::state::save_position_in(&dir, &self.path, place, self.permille, self.words)
    }
}

#[derive(Default)]
pub struct Writer {
    pending: VecDeque<(Weak<Reader>, Snapshot)>,
    active: bool,
    writing: Option<Snapshot>,
    delay: Option<glib::SourceId>,
}

impl Writer {
    /// A quick reopen can precede the write that remembers the previous visit.
    pub fn latest(&self, path: &Path) -> Option<Snapshot> {
        self.pending
            .iter()
            .map(|(_, s)| s)
            .find(|s| s.path == path)
            .or_else(|| self.writing.as_ref().filter(|s| s.path == path))
            .cloned()
    }

    fn replace_pending(&mut self, reader: Weak<Reader>, snapshot: Snapshot) {
        self.pending
            .retain(|(_, older)| older.path != snapshot.path);
        self.pending.push_back((reader, snapshot));
    }

    pub fn enqueue(reader: &Rc<Reader>, snapshot: Snapshot) {
        let writer = Rc::clone(&reader.writer);
        let mut queue = writer.borrow_mut();
        queue.replace_pending(Rc::downgrade(reader), snapshot);
        if queue.active || queue.delay.is_some() {
            return;
        }
        let window = reader.w.window.clone();
        let queue_ref = writer.clone();
        queue.delay = Some(glib::timeout_add_local_once(
            std::time::Duration::from_secs(1),
            move || {
                queue_ref.borrow_mut().delay = None;
                Self::flush(&queue_ref, &window);
            },
        ));
    }

    pub fn flush(writer: &Rc<RefCell<Self>>, window: &gtk4::ApplicationWindow) {
        let mut queue = writer.borrow_mut();
        if let Some(id) = queue.delay.take() {
            id.remove();
        }
        if queue.active || queue.pending.is_empty() {
            return;
        }
        queue.active = true;
        drop(queue);
        // The final window may disappear while its last write is queued.
        let hold = window.application().map(|app| app.hold());
        let writer = writer.clone();
        glib::spawn_future_local(async move {
            let _hold = hold;
            loop {
                let next = writer.borrow_mut().pending.pop_front();
                let Some((reader, snapshot)) = next else {
                    break;
                };
                writer.borrow_mut().writing = Some(snapshot.clone());
                let path = snapshot.path.clone();
                debug(&format!(
                    "save top={} permille={}",
                    snapshot.top, snapshot.permille
                ));
                let result = gio::spawn_blocking(move || snapshot.write())
                    .await
                    .unwrap_or_else(|_| Err(io::Error::other("position writer stopped")));
                writer.borrow_mut().writing = None;
                if let Err(error) = result {
                    let message = format!(
                        "Could not save the reading position for {}: {error}.",
                        reading::shown(&path)
                    );
                    eprintln!("carrel-gtk: {message}");
                    if let Some(reader) = reader.upgrade().filter(|r| !r.s.borrow().closed) {
                        reader.note(&message);
                    }
                }
            }
            writer.borrow_mut().active = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_reports_replace_queued_places_in_order_across_windows() {
        let doc = Arc::new(Document::parse("reading"));
        let snapshot = |path: &str, top| Snapshot {
            path: path.into(),
            doc: doc.clone(),
            top,
            permille: 0,
            words: 1,
        };
        let mut writer = Writer {
            writing: Some(snapshot("a", 1)),
            ..Writer::default()
        };
        assert_eq!(writer.latest(Path::new("a")).unwrap().top, 1);
        for (path, top) in [("a", 2), ("b", 1), ("a", 3)] {
            writer.replace_pending(Weak::new(), snapshot(path, top));
        }
        assert_eq!(writer.latest(Path::new("a")).unwrap().top, 3);
        let order: Vec<_> = writer
            .pending
            .iter()
            .map(|(_, s)| (s.path.as_path(), s.top))
            .collect();
        assert_eq!(order, [(Path::new("b"), 1), (Path::new("a"), 3)]);
    }
}
