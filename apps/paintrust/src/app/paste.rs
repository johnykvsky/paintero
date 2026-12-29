//! Reads the clipboard in the background. The picture comes straight from the program it
//! was copied in, and if that program hangs, it may never come.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use paintrust_core::canvas::Raster;
use paintrust_core::io::{self, FileKind};
use paintrust_core::{Error, Result};

/// Quick answers come without a message flashing up first.
const QUIET: Duration = Duration::from_millis(500);
const PATIENCE: Duration = Duration::from_secs(10);
pub const WAITING: &str = "Waiting for the clipboard…";

const NOTHING: Error = Error::Unavailable("there's no picture on the clipboard");
const NO_ANSWER: Error =
    Error::Unavailable("the program you copied from doesn't answer. Try copying again");
const FAILED: Error = Error::Unavailable("the clipboard couldn't be read");

/// A paste that was asked for and has not arrived yet.
pub struct Pasting {
    answer: Receiver<Result<Raster>>,
    since: Instant,
}

impl Pasting {
    /// `read` runs on a thread of its own, which is left behind if it never ends.
    pub fn start(
        ctx: &egui::Context,
        read: impl FnOnce() -> Result<Raster> + Send + 'static,
    ) -> Self {
        let (send, answer) = channel();
        let ctx = ctx.clone();
        // If no thread can be started, `send` is dropped, which counts as failed.
        let _ = std::thread::Builder::new()
            .name("paste".to_owned())
            .spawn(move || {
                let _ = send.send(read()); // nobody may be waiting any more
                ctx.request_repaint();
            });
        Self {
            answer,
            since: Instant::now(),
        }
    }

    /// What was read, or why nothing was. `None` while there is still hope.
    pub fn poll(&self) -> Option<Result<Raster>> {
        match self.answer.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err(FAILED)),
            Err(TryRecvError::Empty) if self.since.elapsed() >= PATIENCE => Some(Err(NO_ANSWER)),
            Err(TryRecvError::Empty) => None,
        }
    }

    pub fn is_slow(&self) -> bool {
        self.since.elapsed() >= QUIET
    }

    /// When to look again if nothing arrives.
    pub fn next_look(&self) -> Duration {
        let next = if self.is_slow() { PATIENCE } else { QUIET };
        next.saturating_sub(self.since.elapsed())
    }

    #[cfg(test)]
    pub fn pretend_it_took(&mut self, time: Duration) {
        self.since = Instant::now().checked_sub(time).unwrap();
    }
}

/// The picture on the clipboard, or in a copied file.
pub fn read_clipboard() -> Result<Raster> {
    if cfg!(test) {
        return Err(NOTHING); // what the user copied stays theirs
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|_| FAILED)?;
    if let Ok(i) = clipboard.get_image() {
        return Raster::from_rgba8(i.width as u32, i.height as u32, &i.bytes);
    }
    // Copying a file in the file manager gives its name, not its picture.
    picture_among(&clipboard.get().file_list().unwrap_or_default())
}

/// Several files may be copied together, not all of them pictures.
pub fn picture_among(files: &[PathBuf]) -> Result<Raster> {
    let named_like_one = |f: &&PathBuf| FileKind::from_path(f).is_some();
    let file = files.iter().find(named_like_one).or(files.first());
    picture_in(file.ok_or(NOTHING)?)
}

fn picture_in(file: &Path) -> Result<Raster> {
    io::open(file)?.flatten()
}
