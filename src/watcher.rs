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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn watcher_reports_file_modification_in_temp_dir() {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mdtui-watch-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let watcher = FileWatcher::start(&dir).expect("start watcher");
        let file = dir.join("watched.md");
        fs::write(&file, "# initial\n").expect("write file");

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut seen = false;
        while Instant::now() < deadline {
            if let Some(WatchEvent::FileModified(p)) = watcher.try_recv()
                && p.file_name() == file.file_name()
            {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let _ = fs::remove_dir_all(&dir);
        assert!(seen, "expected FileModified event within 2s");
    }
}
