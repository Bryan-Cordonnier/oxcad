//! The open file: its text, what the text means, undo and redo, and saving. The text is the only truth: every change
//! goes through [`Document::set`], which replaces one value.

pub use oxcad_lang::{SaveError, write_atomic};
use oxcad_lang::{SyntaxKind, files_beside, load_with, parse, save_over, set_value};
use oxcad_model::{Diagnostic, Part, Span};
use std::fs;
use std::io;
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

    /// What another text would mean in the place of this one.
    pub fn read(&self, text: &str) -> Result<Part, Diagnostic> {
        read(&self.path, text)
    }

    /// Returns the text we leave.
    fn go_to(&mut self, text: String) -> String {
        self.part = read(&self.path, &text);
        std::mem::replace(&mut self.text, text)
    }

    /// Goes to what somebody else wrote in the file, as one step that can be undone, when nothing is unsaved. A text
    /// that does not load is left alone: it may be half written.
    pub fn take_disk_changes(&mut self) -> bool {
        if !self.is_saved() {
            return false;
        }
        let Ok(text) = fs::read_to_string(&self.path) else { return false };
        if text == self.saved || self.read(&text).is_err() {
            return false;
        }
        self.saved = text.clone();
        self.replace(text)
    }

    /// Never overwrites what somebody else wrote, unless `force`.
    pub fn save(&mut self, force: bool) -> Result<(), SaveError> {
        if self.is_saved() && !force {
            return Ok(());
        }
        save_over(&self.path, (!force).then_some(self.saved.as_str()), &self.text)?;
        self.saved = self.text.clone();
        Ok(())
    }
}

fn read(path: &Path, text: &str) -> Result<Part, Diagnostic> {
    let part = load_with(text, &files_beside(path));
    part.map_err(|errors| errors.into_iter().next().expect("a failed load gives a reason"))
}
