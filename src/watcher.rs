use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

#[derive(Debug, Clone)]
pub enum WatchEvent {
    FileModified(PathBuf),
    TreeChanged,
}

/// Lightweight filesystem watcher for live auto-reload of the active file and sidebar tree.
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<WatchEvent>,
}

impl FileWatcher {
    pub fn start(root: &Path) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(event) = res else {
                return;
            };
            match event.kind {
                EventKind::Modify(_) | EventKind::Create(_) => {
                    for path in event.paths {
                        let _ = tx.send(WatchEvent::FileModified(path));
                    }
                }
                EventKind::Remove(_) => {
                    let _ = tx.send(WatchEvent::TreeChanged);
                }
                _ => {}
            }
        })
        .ok()?;

        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        Some(Self {
            _watcher: watcher,
            rx,
        })
    }

    pub fn try_recv(&self) -> Option<WatchEvent> {
        self.rx.try_recv().ok()
    }
}
