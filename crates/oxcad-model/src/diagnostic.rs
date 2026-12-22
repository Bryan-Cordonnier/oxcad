/// Byte range in the source text.
pub type Span = std::ops::Range<usize>;

/// An error the user can act on. Codes are stable: the interface translates from them.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub hint: Option<String>,
    /// The largest value accepted there, in mm or degrees, when it is known: for a dimension that is too large.
    pub limit: Option<f64>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self { code, message: message.into(), span, hint: None, limit: None }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_limit(mut self, limit: f64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Line and column, both from 1; the column counts characters, not bytes.
    pub fn line_col(&self, text: &str) -> (usize, usize) {
        let before = &text[..self.span.start];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        (before.matches('\n').count() + 1, before[line_start..].chars().count() + 1)
    }

    /// `error E0103 at bracket.part:12:5: message`, then the hint if any.
    pub fn render(&self, file: &str, text: &str) -> String {
        let (line, col) = self.line_col(text);
        let mut out = format!("error {} at {file}:{line}:{col}: {}", self.code, self.message);
        if let Some(hint) = &self.hint {
            out += &format!("\n  hint: {hint}");
        }
        out
    }
}
