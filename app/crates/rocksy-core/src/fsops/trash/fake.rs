//! The trash of the tests: a folder.

use super::{unavailable, Trash};
use crate::error::{ApiError, ErrorKind, Result};
use crate::fsops::{create_dir_new, rename_no_replace};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Moves each item into its own numbered subfolder of a folder that must be
/// outside the vault, on the same volume. Compiled for tests only.
#[derive(Debug)]
pub struct FakeTrash {
    bin: PathBuf,
    refuse: AtomicBool,
    asked: Mutex<Vec<PathBuf>>,
}

impl FakeTrash {
    /// A trash in the folder `bin`, created when first used.
    pub fn new(bin: &Path) -> Self {
        Self { bin: bin.to_path_buf(), refuse: AtomicBool::new(false), asked: Mutex::new(Vec::new()) }
    }

    /// From now on, answer `trash_unavailable` (or stop doing so).
    pub fn refuse(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    /// Every path asked for, refused ones included.
    pub fn asked(&self) -> Vec<PathBuf> {
        self.asked.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Trash for FakeTrash {
    fn trash(&self, path: &Path) -> Result<()> {
        let slot = {
            let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
            asked.push(path.to_path_buf());
            self.bin.join((asked.len() - 1).to_string())
        };
        if self.refuse.load(Ordering::SeqCst) {
            return Err(unavailable("told to refuse", path));
        }
        fs::symlink_metadata(path)
            .map_err(|e| ApiError::from_io(&e, format!("cannot inspect {}", path.display())))?;
        let name = path.file_name().ok_or_else(|| unavailable("no file name", path))?;
        fs::create_dir_all(&self.bin)?;
        create_dir_new(&slot)?;
        rename_no_replace(path, &slot.join(name), &mut || Ok(())).map_err(|e| match e.kind {
            ErrorKind::NotFound => e,
            _ => unavailable(e.message, path),
        })
    }
}
