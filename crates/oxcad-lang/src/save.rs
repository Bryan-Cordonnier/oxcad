//! Writing files without ever losing what was there. For every program that edits parts.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// Somebody else, an AI agent for instance, wrote or removed the file since we read it.
    ChangedElsewhere,
    Disk,
}

/// Replaces the text of a part, unless the file no longer holds `known`, the text that was last read or written.
/// `None` writes whatever is there.
pub fn save_over(path: &Path, known: Option<&str>, text: &str) -> Result<(), SaveError> {
    if known.is_some_and(|known| fs::read(path).ok().as_deref() != Some(known.as_bytes())) {
        return Err(SaveError::ChangedElsewhere);
    }
    write_atomic(path, text.as_bytes()).map_err(|_| SaveError::Disk)
}

/// Writes next to the file then takes its place: a power cut leaves the old file or the new one, never half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = folder.join(name);
    let write = || {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(&temporary)?;
        file.write_all(bytes)?;
        if let Ok(old) = fs::metadata(path) {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        // The rename itself must reach the disk; some file systems refuse to sync a folder, the file is there anyway.
        let _ = File::open(folder).and_then(|f| f.sync_all());
        Ok(())
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
