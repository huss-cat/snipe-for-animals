use crate::recorder::{self, describe};
use huss_notifier::{Answer, Upload, Uploader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const RETRY_AFTER: Duration = Duration::from_mins(5);

pub struct Outbox {
    directory: PathBuf,
    uploader: Uploader,
    wake: Mutex<Sender<()>>,
}

impl Outbox {
    pub fn open(directory: PathBuf, uploader: Uploader) -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let outbox = Arc::new(Self {
            directory,
            uploader,
            wake: Mutex::new(wake),
        });
        let sending = Arc::clone(&outbox);
        thread::spawn(move || sending.run(&woken));
        outbox
    }

    pub fn error(self: &Arc<Self>, name: &str, zip: Vec<u8>) {
        match recorder::store(&self.directory, name, &zip) {
            Ok(()) => self.wake(),
            Err(error) => {
                let outbox = Arc::clone(self);
                thread::spawn(move || {
                    if let Some(mut details) = describe(&zip) {
                        details.message =
                            format!("{}\nCouldn't save this report: {error}", details.message);
                        outbox.uploader.upload(Upload::Error, &details, &zip);
                    }
                });
            }
        }
    }

    fn wake(&self) {
        let _ = self
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(());
    }

    fn run(&self, woken: &Receiver<()>) {
        loop {
            let mut waiting = false;
            for path in recorder::reports(&self.directory) {
                if self.settled(&path) {
                    let _ = std::fs::remove_file(path);
                } else {
                    waiting = true;
                }
            }
            if waiting {
                let _ = woken.recv_timeout(RETRY_AFTER);
            } else if woken.recv().is_err() {
                return;
            }
        }
    }

    fn settled(&self, path: &Path) -> bool {
        let Ok(zip) = std::fs::read(path) else {
            return false;
        };
        describe(&zip).is_none_or(|details| {
            self.uploader.upload(Upload::Error, &details, &zip) != Answer::Failed
        })
    }
}
