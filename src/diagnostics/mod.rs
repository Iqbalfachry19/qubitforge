//! Diagnostics with source spans and structured compiler errors.

use std::fmt;

/// A byte range within a source string, with 1-based line and column info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    /// Start byte offset (inclusive).
    pub start: usize,
    /// End byte offset (exclusive).
    pub end: usize,
    /// 1-based line number of `start`.
    pub line: usize,
    /// 1-based column number (in bytes/ASCII chars) of `start`.
    pub column: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize, line: usize, column: usize) -> Self {
        Self {
            start,
            end,
            line,
            column,
        }
    }

    /// Merge two spans into the smallest span covering both.
    pub fn merge(self, other: Self) -> Self {
        let (start, line, column) = if self.start <= other.start {
            (self.start, self.line, self.column)
        } else {
            (other.start, other.line, other.column)
        };
        let end = self.end.max(other.end);
        Self {
            start,
            end,
            line,
            column,
        }
    }
}

/// Severity of a compiler diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
        }
    }
}

/// A structured compiler diagnostic emitted by any pipeline stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Option<Span>,
    pub note: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Option<Span>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Option<Span>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Render the diagnostic with optional source context and caret underline.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut out = format!("{}[{}]: {}", self.severity, self.code, self.message);
        if let Some(span) = self.span {
            out.push_str(&format!("\n  --> line {}, column {}", span.line, span.column));
            if let Some(src) = source {
                if let Some(line_text) = src.lines().nth(span.line.saturating_sub(1)) {
                    let gutter = span.line.to_string();
                    let pad = " ".repeat(gutter.len());
                    let caret_offset = span.column.saturating_sub(1);
                    let caret_len = span.end.saturating_sub(span.start).max(1);
                    let max_len = line_text.len().saturating_sub(caret_offset).max(1);
                    let carets = "^".repeat(caret_len.min(max_len));
                    out.push_str(&format!(
                        "\n  {pad} |\n  {gutter} | {line_text}\n  {pad} | {}{carets}",
                        " ".repeat(caret_offset)
                    ));
                }
            }
        }
        if let Some(note) = &self.note {
            out.push_str(&format!("\n  = note: {note}"));
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.render(None))
    }
}
