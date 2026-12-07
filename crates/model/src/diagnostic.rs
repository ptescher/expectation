//! Errors and warnings about a suite, pointing at the lines they're about.

use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::sync::Arc;

/// A line in a source file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    pub file: Arc<str>,
    /// 1-based.
    pub line: u32,
}

impl Span {
    pub fn new(file: &str, line: u32) -> Self {
        Span {
            file: file.into(),
            line,
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// The text of every file in a suite, so diagnostics can quote the lines they point at.
#[derive(Clone, Debug, Default)]
pub struct Sources(BTreeMap<Arc<str>, String>);

impl Sources {
    pub fn insert(&mut self, file: Arc<str>, text: String) {
        self.0.insert(file, text);
    }

    pub fn line(&self, span: &Span) -> Option<&str> {
        self.0
            .get(&span.file)?
            .lines()
            .nth(span.line.checked_sub(1)? as usize)
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(|k| &**k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    /// Stable short name, e.g. "conflict" or "unknown-step".
    pub code: &'static str,
    pub message: String,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn new(severity: Severity, code: &'static str, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            code,
            message: message.into(),
            labels: vec![],
            notes: vec![],
            help: None,
        }
    }

    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message)
    }

    pub fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }

    pub fn note(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, code, message)
    }

    pub fn at(mut self, span: &Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span: span.clone(),
            message: message.into(),
        });
        self
    }

    pub fn note_that(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Where it sorts: by its first label's file and line.
    pub fn sort_key(&self) -> (Option<&Span>, Severity) {
        (self.labels.first().map(|l| &l.span), self.severity)
    }

    /// Rendered like a compiler message, quoting each labelled line.
    pub fn render(&self, sources: &Sources) -> String {
        let mut s = String::new();
        let level = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        let _ = writeln!(s, "{level}[{}]: {}", self.code, self.message);
        for label in &self.labels {
            let _ = writeln!(s, "  --> {}", label.span);
            if let Some(line) = sources.line(&label.span) {
                let _ = writeln!(s, "   | {}", line.trim_end());
            }
            if !label.message.is_empty() {
                let _ = writeln!(s, "   = {}", label.message);
            }
        }
        for note in &self.notes {
            let _ = writeln!(s, "   = note: {note}");
        }
        if let Some(help) = &self.help {
            let _ = writeln!(s, "   = help: {help}");
        }
        s
    }
}

/// `s` as a JSON string, quotes included.
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

impl Diagnostic {
    /// As a JSON object: severity, code, message, the first label's file and line, every label,
    /// notes and help. `extra` is more members to put in it, already written (`"a": 1`).
    pub fn json(&self, extra: &[String]) -> String {
        let q = |s: &str| json_string(s);
        let at = self.labels.first();
        let mut m = vec![
            format!("\"severity\": {}", q(self.severity.name())),
            format!("\"code\": {}", q(self.code)),
            format!("\"message\": {}", q(&self.message)),
            format!(
                "\"file\": {}",
                at.map_or("null".into(), |l| q(&l.span.file))
            ),
            format!(
                "\"line\": {}",
                at.map_or("null".into(), |l| l.span.line.to_string())
            ),
            format!(
                "\"labels\": [{}]",
                self.labels
                    .iter()
                    .map(|l| format!(
                        "{{\"file\": {}, \"line\": {}, \"message\": {}}}",
                        q(&l.span.file),
                        l.span.line,
                        q(&l.message)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "\"notes\": [{}]",
                self.notes
                    .iter()
                    .map(|n| q(n))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "\"help\": {}",
                self.help.as_deref().map_or("null".into(), q)
            ),
        ];
        m.extend(extra.iter().cloned());
        format!("{{{}}}", m.join(", "))
    }

    /// As a GitHub Actions workflow command, so the check shows on the lines of a pull request.
    pub fn github(&self) -> String {
        // Workflow commands end at a newline and use `%`, `:` and `,` themselves.
        let data = |s: &str| {
            s.replace('%', "%25")
                .replace('\r', "%0D")
                .replace('\n', "%0A")
        };
        let prop = |s: &str| data(s).replace(':', "%3A").replace(',', "%2C");
        let level = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "notice",
        };
        let mut text = self.message.clone();
        for n in &self.notes {
            text.push_str(&format!("\nnote: {n}"));
        }
        if let Some(h) = &self.help {
            text.push_str(&format!("\nhelp: {h}"));
        }
        let place = self.labels.first().map_or(String::new(), |l| {
            format!("file={},line={},", prop(&l.span.file), l.span.line)
        });
        format!(
            "::{level} {place}title={}::{}",
            prop(self.code),
            data(&text)
        )
    }
}

pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(Diagnostic::is_error)
}

/// All diagnostics rendered, errors and warnings sorted by position, with a count at the end.
pub fn render_all(diagnostics: &[Diagnostic], sources: &Sources) -> String {
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    let mut s = String::new();
    for d in &sorted {
        s.push_str(&d.render(sources));
        s.push('\n');
    }
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let plural = |n: usize, w: &str| {
        if n == 1 {
            format!("1 {w}")
        } else {
            format!("{n} {w}s")
        }
    };
    let _ = writeln!(
        s,
        "{}, {}",
        plural(errors, "error"),
        plural(warnings, "warning")
    );
    s
}
