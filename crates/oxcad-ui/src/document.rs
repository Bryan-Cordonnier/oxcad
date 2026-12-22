//! The open file: its text, what the text means, undo and redo, and saving. The text is the only truth: every change
//! goes through [`Document::set`], which replaces one value.

use oxcad_lang::{SyntaxKind, load_with, parse, set_value};
use oxcad_model::{Diagnostic, Part, Span};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Document {
    path: PathBuf,
    text: String,
    /// The text as last read from or written to the disk.
    saved: String,
    part: Result<Part, Diagnostic>,
    undo: Vec<String>,
    redo: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// Somebody else, an AI agent for instance, wrote or removed the file since we read it.
    ChangedElsewhere,
    Disk,
}

impl Document {
    pub fn open(path: &Path) -> io::Result<Self> {
        // The real path, so that saving never replaces a link by a file.
        let path = path.canonicalize()?;
        let text = fs::read_to_string(&path)?;
        Ok(Self { saved: text.clone(), part: read(&path, &text), path, text, undo: Vec::new(), redo: Vec::new() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn part(&self) -> Result<&Part, &Diagnostic> {
        self.part.as_ref()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn is_saved(&self) -> bool {
        self.text == self.saved
    }

    /// Replaces one value. A text that would no longer load is refused. Says whether something changed.
    pub fn set(&mut self, block: &str, name: &str, value: &str) -> Result<bool, Diagnostic> {
        let text = self.with(block, name, value)?;
        Ok(self.replace(text))
    }

    /// The text that [`Self::set`] would give.
    pub fn with(&self, block: &str, name: &str, value: &str) -> Result<String, Diagnostic> {
        let text = set_value(&self.text, block, name, value)?;
        read(&self.path, &text)?;
        Ok(text)
    }

    /// Replaces one coordinate of a list of points, `span` being where it is written.
    pub fn set_in_list(&mut self, block: &str, name: &str, span: &Span, value: &str) -> Result<bool, Diagnostic> {
        let list = parse(&self.text)
            .root
            .descendants()
            .filter(|n| n.kind() == SyntaxKind::List)
            .map(|n| usize::from(n.text_range().start())..usize::from(n.text_range().end()))
            .find(|r| r.start <= span.start && span.end <= r.end)
            .ok_or_else(|| Diagnostic::new("E0104", "no list here", span.clone()))?;
        let edited = format!("{}{value}{}", &self.text[list.start..span.start], &self.text[span.end..list.end]);
        self.set(block, name, &edited)
    }

    /// Goes to another text as one step that can be undone.
    pub fn replace(&mut self, text: String) -> bool {
        if text == self.text {
            return false;
        }
        let current = self.go_to(text);
        self.undo.push(current);
        self.redo.clear();
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(text) = self.undo.pop() else { return false };
        let current = self.go_to(text);
        self.redo.push(current);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(text) = self.redo.pop() else { return false };
        let current = self.go_to(text);
        self.undo.push(current);
        true
    }

    /// Returns the text we leave.
    fn go_to(&mut self, text: String) -> String {
        self.part = read(&self.path, &text);
        std::mem::replace(&mut self.text, text)
    }

    /// Never overwrites what somebody else wrote, unless `force`.
    pub fn save(&mut self, force: bool) -> Result<(), SaveError> {
        if self.is_saved() && !force {
            return Ok(());
        }
        if !force && fs::read(&self.path).ok().as_deref() != Some(self.saved.as_bytes()) {
            return Err(SaveError::ChangedElsewhere);
        }
        write_atomic(&self.path, self.text.as_bytes()).map_err(|_| SaveError::Disk)?;
        self.saved = self.text.clone();
        Ok(())
    }
}

/// Another part it uses is looked for next to it.
fn read(path: &Path, text: &str) -> Result<Part, Diagnostic> {
    let other = |file: &str| fs::read_to_string(path.with_file_name(file)).map_err(|e| e.to_string());
    load_with(text, &other).map_err(|errors| errors.into_iter().next().expect("a failed load gives a reason"))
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
