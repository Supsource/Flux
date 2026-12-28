//! Fixed bundled grammars and queries. No repository tooling or injection callbacks.
use super::*;
use std::{ops::Range, path::Path, sync::OnceLock};
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Keyword,
    String,
    Number,
    Comment,
    Function,
    Type,
    Constant,
    Property,
}
#[derive(Debug)]
pub struct Span {
    pub range: Range<usize>,
    pub tone: Tone,
}
const TONES: [Tone; 8] = [
    Tone::Keyword,
    Tone::String,
    Tone::Number,
    Tone::Comment,
    Tone::Function,
    Tone::Type,
    Tone::Constant,
    Tone::Property,
];
fn grammar(path: &Path) -> Option<&'static HighlightConfiguration> {
    static CONFIG: [OnceLock<Option<HighlightConfiguration>>; 4] = [const { OnceLock::new() }; 4];
    let (i, lang, name, query) = match path.extension()?.to_str()? {
        "rs" => (
            0,
            tree_sitter_rust::LANGUAGE,
            "rust",
            tree_sitter_rust::HIGHLIGHTS_QUERY,
        ),
        "js" | "jsx" | "mjs" | "cjs" => (
            1,
            tree_sitter_javascript::LANGUAGE,
            "javascript",
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        ),
        "py" | "pyi" => (
            2,
            tree_sitter_python::LANGUAGE,
            "python",
            tree_sitter_python::HIGHLIGHTS_QUERY,
        ),
        "json" => (
            3,
            tree_sitter_json::LANGUAGE,
            "json",
            tree_sitter_json::HIGHLIGHTS_QUERY,
        ),
        _ => return None,
    };
    CONFIG[i]
        .get_or_init(|| {
            let mut config = HighlightConfiguration::new(lang.into(), name, query, "", "").ok()?;
            config.configure(&[
                "keyword", "string", "number", "comment", "function", "type", "constant",
                "property",
            ]);
            Some(config)
        })
        .as_ref()
}
pub fn highlight(path: &Path, text: &str, c: &Cancel) -> Result<Vec<Span>> {
    c.check()?;
    if text.len() > 192 * 1024 {
        return Ok(vec![]);
    }
    let Some(config) = grammar(path) else {
        return Ok(vec![]);
    };
    let mut parser = Highlighter::new();
    let Ok(events) = parser.highlight(config, text.as_bytes(), None, Some(&c.1), |_| None) else {
        c.check()?;
        return Ok(vec![]);
    };
    let mut spans = vec![];
    let mut stack = vec![];
    for event in events {
        c.check()?;
        match event {
            Ok(HighlightEvent::HighlightStart(h)) => stack.push(h.0),
            Ok(HighlightEvent::HighlightEnd) => {
                stack.pop();
            }
            Ok(HighlightEvent::Source { start, end }) => {
                if let Some(tone) = stack.last().and_then(|&i| TONES.get(i)) {
                    spans.push(Span {
                        range: start..end,
                        tone: *tone,
                    });
                    if spans.len() > 30000 {
                        return Ok(vec![]);
                    }
                }
            }
            Err(_) => {
                c.check()?;
                return Ok(vec![]);
            }
        }
    }
    Ok(spans)
}
