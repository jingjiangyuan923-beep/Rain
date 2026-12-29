//! Tree-sitter offline incremental syntax highlighting for all 11 Rain grammars.
//! Mirrors `Sources/RainSyntax/Grammar.swift`, `HighlightQuery.swift`, and `TreeSyntax.swift`,
//! operating natively on UTF-8 byte offsets matching `ropey::Rope`.

use crate::core::theme::colors;
use regex::Regex;
use ropey::Rope;
use std::collections::{hash_map::Entry, HashMap};
use std::ops::Range;
use std::path::Path;
use tree_sitter::{
    InputEdit, Language, Node, Parser, Point, Query, QueryCursor, QueryPredicateArg,
    StreamingIterator, TextProvider, Tree,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grammar {
    Swift,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    C,
    Cpp,
    Go,
    Rust,
    Bash,
    Json,
}

impl Grammar {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        match ext.as_deref() {
            Some("swift") => Some(Self::Swift),
            Some("py" | "pyw" | "pyi") => Some(Self::Python),
            Some("js" | "jsx" | "mjs" | "cjs") => Some(Self::JavaScript),
            Some("ts" | "mts" | "cts") => Some(Self::TypeScript),
            Some("tsx") => Some(Self::Tsx),
            Some("c") => Some(Self::C),
            Some("cpp" | "cc" | "cxx" | "h" | "hpp" | "hh" | "hxx") => Some(Self::Cpp),
            Some("go") => Some(Self::Go),
            Some("rs") => Some(Self::Rust),
            Some("bash" | "sh" | "zsh") => Some(Self::Bash),
            Some("json" | "jsonc" | "jsonl") => Some(Self::Json),
            _ => {
                let name = path.file_name().and_then(|n| n.to_str())?;
                if matches!(name, ".bashrc" | ".bash_profile" | ".zshrc" | ".zprofile") {
                    Some(Self::Bash)
                } else {
                    None
                }
            }
        }
    }

    pub fn language(self) -> Language {
        match self {
            Self::Swift => tree_sitter_swift::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Bash => tree_sitter_bash::LANGUAGE.into(),
            Self::Json => tree_sitter_json::LANGUAGE.into(),
        }
    }

    pub fn query_source(self) -> String {
        match self {
            Self::Swift => tree_sitter_swift::HIGHLIGHTS_QUERY.to_string(),
            Self::Python => tree_sitter_python::HIGHLIGHTS_QUERY.to_string(),
            Self::JavaScript => format!(
                "{}\n{}",
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
            Self::TypeScript => format!(
                "{}\n{}",
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY
            ),
            Self::Tsx => format!(
                "{}\n{}\n{}",
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
            Self::C => tree_sitter_c::HIGHLIGHT_QUERY.to_string(),
            Self::Cpp => format!(
                "{}\n{}",
                tree_sitter_c::HIGHLIGHT_QUERY,
                tree_sitter_cpp::HIGHLIGHT_QUERY
            ),
            Self::Go => tree_sitter_go::HIGHLIGHTS_QUERY.to_string(),
            Self::Rust => tree_sitter_rust::HIGHLIGHTS_QUERY.to_string(),
            Self::Bash => tree_sitter_bash::HIGHLIGHT_QUERY.to_string(),
            Self::Json => tree_sitter_json::HIGHLIGHTS_QUERY.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub range: Range<usize>,
    pub rgb: u32,
}

fn color_for_capture(name: &str) -> Option<u32> {
    match name {
        "string.special.key" | "property" | "variable.member" => return Some(colors::SYN_PROPERTY),
        "variable.builtin" | "function.builtin" | "escape" | "string.escape" | "string.regexp" => {
            return Some(colors::SYN_BUILTIN);
        }
        "embedded" => return Some(colors::SYN_EMBEDDED),
        "punctuation.special" => return Some(colors::SYN_OPERATOR),
        _ => {}
    }
    match name.split('.').next()? {
        "keyword" | "attribute" => Some(colors::SYN_KEYWORD),
        "type" | "constructor" => Some(colors::SYN_TYPE),
        "number" | "constant" | "boolean" => Some(colors::SYN_NUMBER),
        "operator" => Some(colors::SYN_OPERATOR),
        "function" => Some(colors::SYN_FUNCTION),
        "comment" => Some(colors::SYN_COMMENT),
        "string" => Some(colors::SYN_STRING),
        "tag" => Some(colors::SYN_TAG),
        _ => None,
    }
}

pub struct CompiledQuery {
    query: Query,
    colors: Vec<Option<u32>>,
    generic_string: Option<u32>,
    predicates: HashMap<usize, Regex>,
}

impl CompiledQuery {
    pub fn compile(grammar: Grammar) -> Option<Self> {
        let lang = grammar.language();
        let src = grammar.query_source();
        let query = Query::new(&lang, &src).ok()?;
        let mut capture_colors = Vec::with_capacity(query.capture_names().len());
        let mut generic_string = None;
        for (idx, name) in query.capture_names().iter().enumerate() {
            if *name == "string" {
                generic_string = Some(idx as u32);
            }
            capture_colors.push(color_for_capture(name));
        }

        let mut predicates = HashMap::new();
        for pat in 0..query.pattern_count() {
            for pred in query.general_predicates(pat) {
                let op = pred.operator.as_ref();
                if op != "match?" && op != "eq?" {
                    continue;
                }
                if let Some(QueryPredicateArg::String(val)) = pred.args.get(1) {
                    let pattern = if op == "match?" {
                        val.to_string()
                    } else {
                        format!("^{}$", regex::escape(val))
                    };
                    if let Ok(re) = Regex::new(&pattern) {
                        predicates.insert(pat, re);
                    }
                }
            }
        }

        Some(Self {
            query,
            colors: capture_colors,
            generic_string,
            predicates,
        })
    }

    pub fn captures(
        &self,
        tree: &Tree,
        source: &str,
        byte_range: Range<usize>,
    ) -> Vec<HighlightSpan> {
        if byte_range.is_empty() {
            return Vec::new();
        }
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(byte_range.clone());
        let mut spans: Vec<HighlightSpan> = Vec::new();
        let bytes = source.as_bytes();
        let mut iter = cursor.captures(&self.query, tree.root_node(), bytes);
        while let Some((m, cap_idx)) = iter.next() {
            let cap = m.captures[*cap_idx];
            let Some(rgb) = self.colors.get(cap.index as usize).copied().flatten() else {
                continue;
            };
            let full = cap.node.start_byte()..cap.node.end_byte();
            let start = full.start.max(byte_range.start);
            let end = full.end.min(byte_range.end);
            if start >= end {
                continue;
            }
            if let Some(re) = self.predicates.get(&m.pattern_index) {
                if let Some(slice) = source.get(full.clone()) {
                    if !re.is_match(slice) {
                        continue;
                    }
                }
            }
            let clipped = start..end;
            if spans.last().map(|s| s.range == clipped).unwrap_or(false) {
                if Some(cap.index) == self.generic_string {
                    continue;
                }
                spans.pop();
            }
            spans.push(HighlightSpan {
                range: clipped,
                rgb,
            });
        }
        flatten_spans(spans)
    }

    /// Run Tree-sitter highlight captures directly over `ropey::Rope` chunks without allocating a
    /// contiguous copy of the document.
    pub fn captures_rope(
        &self,
        tree: &Tree,
        rope: &Rope,
        byte_range: Range<usize>,
    ) -> Vec<HighlightSpan> {
        if byte_range.is_empty() {
            return Vec::new();
        }
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(byte_range.clone());
        let mut spans: Vec<HighlightSpan> = Vec::new();
        let mut iter = cursor.captures(&self.query, tree.root_node(), RopeTextProvider(rope));
        while let Some((m, cap_idx)) = iter.next() {
            let cap = m.captures[*cap_idx];
            let Some(rgb) = self.colors.get(cap.index as usize).copied().flatten() else {
                continue;
            };
            let full = cap.node.start_byte()..cap.node.end_byte();
            let start = full.start.max(byte_range.start);
            let end = full.end.min(byte_range.end);
            if start >= end || full.end > rope.len_bytes() {
                continue;
            }
            if let Some(re) = self.predicates.get(&m.pattern_index) {
                let slice = rope.byte_slice(full);
                let matched = match slice.as_str() {
                    Some(s) => re.is_match(s),
                    None => re.is_match(&slice.to_string()),
                };
                if !matched {
                    continue;
                }
            }
            let clipped = start..end;
            if spans.last().map(|s| s.range == clipped).unwrap_or(false) {
                if Some(cap.index) == self.generic_string {
                    continue;
                }
                spans.pop();
            }
            spans.push(HighlightSpan {
                range: clipped,
                rgb,
            });
        }
        flatten_spans(spans)
    }
}

struct RopeTextProvider<'a>(&'a Rope);

impl<'a> TextProvider<&'a [u8]> for RopeTextProvider<'a> {
    type I = std::iter::Map<ropey::iter::Chunks<'a>, fn(&'a str) -> &'a [u8]>;

    fn text(&mut self, node: Node) -> Self::I {
        let len = self.0.len_bytes();
        let start = node.start_byte().min(len);
        let end = node.end_byte().min(len).max(start);
        self.0
            .byte_slice(start..end)
            .chunks()
            .map(str::as_bytes as fn(&'a str) -> &'a [u8])
    }
}

/// Normalize potentially nested/overlapping Tree-sitter captures into strictly disjoint,
/// monotonically ascending `HighlightSpan`s (inner/later captures override outer ones).
/// Guarantees exact O(log N) binary search in `line_highlight_segments` even across
/// multi-line strings, template literals, and block comments.
pub fn flatten_spans(raw: Vec<HighlightSpan>) -> Vec<HighlightSpan> {
    let mut out: Vec<HighlightSpan> = Vec::with_capacity(raw.len());
    let mut tail: Vec<HighlightSpan> = Vec::new();
    for span in raw {
        if span.range.is_empty() {
            continue;
        }
        if out
            .last()
            .map(|last| span.range.start >= last.range.end)
            .unwrap_or(true)
        {
            out.push(span);
            continue;
        }
        tail.clear();
        while out
            .last()
            .is_some_and(|last| last.range.end > span.range.start)
        {
            if let Some(popped) = out.pop() {
                tail.push(popped);
            }
        }
        tail.reverse();
        let mut right_pieces: Vec<HighlightSpan> = Vec::new();
        for prev in tail.drain(..) {
            if prev.range.start < span.range.start {
                out.push(HighlightSpan {
                    range: prev.range.start..span.range.start,
                    rgb: prev.rgb,
                });
            }
            if prev.range.end > span.range.end {
                right_pieces.push(HighlightSpan {
                    range: span.range.end.max(prev.range.start)..prev.range.end,
                    rgb: prev.rgb,
                });
            }
        }
        out.push(span);
        out.extend(right_pieces);
    }
    out
}

pub struct SyntaxEngine {
    parsers: HashMap<Grammar, Parser>,
    queries: HashMap<Grammar, CompiledQuery>,
}

impl Default for SyntaxEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxEngine {
    pub fn new() -> Self {
        Self {
            parsers: HashMap::new(),
            queries: HashMap::new(),
        }
    }

    pub fn highlight_full(
        &mut self,
        grammar: Grammar,
        source: &str,
    ) -> Option<(Tree, Vec<HighlightSpan>)> {
        if source.is_empty() {
            return None;
        }
        let parser = self.ensure_parser(grammar)?;
        let tree = parser.parse(source, None)?;
        let query = self.ensure_query(grammar)?;
        let spans = query.captures(&tree, source, 0..source.len());
        Some((tree, spans))
    }

    /// Parse and highlight a `ropey::Rope` snapshot directly from its internal UTF-8 chunks
    /// without copying the document into a flat `String`.
    pub fn highlight_rope(
        &mut self,
        grammar: Grammar,
        rope: &Rope,
    ) -> Option<(Tree, Vec<HighlightSpan>)> {
        let total_bytes = rope.len_bytes();
        if total_bytes == 0 {
            return None;
        }
        let parser = self.ensure_parser(grammar)?;
        let mut read_chunk = |byte_offset: usize, _position: Point| -> &[u8] {
            if byte_offset >= total_bytes {
                return &[];
            }
            let (chunk, chunk_byte_idx, _, _) = rope.chunk_at_byte(byte_offset);
            &chunk.as_bytes()[byte_offset - chunk_byte_idx..]
        };
        let tree = parser.parse_with_options(&mut read_chunk, None, None)?;
        let query = self.ensure_query(grammar)?;
        let spans = query.captures_rope(&tree, rope, 0..total_bytes);
        Some((tree, spans))
    }

    pub fn highlight_incremental(
        &mut self,
        grammar: Grammar,
        source: &str,
        previous: Option<&Tree>,
        edit: Option<InputEdit>,
        visible_range: Range<usize>,
    ) -> Option<(Tree, Vec<HighlightSpan>)> {
        if source.is_empty() {
            return None;
        }
        let mut edited_prev = previous.cloned();
        if let (Some(tree), Some(e)) = (edited_prev.as_mut(), edit) {
            tree.edit(&e);
        }
        let parser = self.ensure_parser(grammar)?;
        let tree = parser.parse(source, edited_prev.as_ref())?;
        let query = self.ensure_query(grammar)?;
        let clamped = visible_range.start.min(source.len())..visible_range.end.min(source.len());
        let spans = query.captures(&tree, source, clamped);
        Some((tree, spans))
    }

    fn ensure_parser(&mut self, grammar: Grammar) -> Option<&mut Parser> {
        if let Entry::Vacant(e) = self.parsers.entry(grammar) {
            let mut p = Parser::new();
            p.set_language(&grammar.language()).ok()?;
            e.insert(p);
        }
        self.parsers.get_mut(&grammar)
    }

    fn ensure_query(&mut self, grammar: Grammar) -> Option<&CompiledQuery> {
        if let Entry::Vacant(e) = self.queries.entry(grammar) {
            let q = CompiledQuery::compile(grammar)?;
            e.insert(q);
        }
        self.queries.get(&grammar)
    }
}

pub fn make_input_edit(
    start_byte: usize,
    old_end_byte: usize,
    new_end_byte: usize,
    start_point: (usize, usize),
    old_end_point: (usize, usize),
    new_end_point: (usize, usize),
) -> InputEdit {
    InputEdit {
        start_byte,
        old_end_byte,
        new_end_byte,
        start_position: Point::new(start_point.0, start_point.1),
        old_end_position: Point::new(old_end_point.0, old_end_point.1),
        new_end_position: Point::new(new_end_point.0, new_end_point.1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_rain_extensions() {
        assert_eq!(
            Grammar::from_path(Path::new("a.swift")),
            Some(Grammar::Swift)
        );
        assert_eq!(Grammar::from_path(Path::new("a.py")), Some(Grammar::Python));
        assert_eq!(
            Grammar::from_path(Path::new("a.jsx")),
            Some(Grammar::JavaScript)
        );
        assert_eq!(
            Grammar::from_path(Path::new("a.ts")),
            Some(Grammar::TypeScript)
        );
        assert_eq!(Grammar::from_path(Path::new("a.tsx")), Some(Grammar::Tsx));
        assert_eq!(Grammar::from_path(Path::new("a.c")), Some(Grammar::C));
        assert_eq!(Grammar::from_path(Path::new("a.hpp")), Some(Grammar::Cpp));
        assert_eq!(Grammar::from_path(Path::new("a.go")), Some(Grammar::Go));
        assert_eq!(Grammar::from_path(Path::new("a.rs")), Some(Grammar::Rust));
        assert_eq!(Grammar::from_path(Path::new(".zshrc")), Some(Grammar::Bash));
        assert_eq!(Grammar::from_path(Path::new("a.json")), Some(Grammar::Json));
        assert_eq!(Grammar::from_path(Path::new("a.txt")), None);
    }

    #[test]
    fn compiles_and_highlights_all_grammars() {
        let mut engine = SyntaxEngine::new();
        let samples: &[(Grammar, &str)] = &[
            (Grammar::Rust, "fn main() { let x = \"中文\"; // ok\n}"),
            (
                Grammar::Python,
                "def greet(name):\n    return f'hi {name}'\n",
            ),
            (
                Grammar::JavaScript,
                "export function f(x) { return x + 1; }",
            ),
            (Grammar::TypeScript, "const n: number = 42;"),
            (Grammar::Tsx, "export const C = () => <div>hi</div>;"),
            (Grammar::C, "int main(void) { return 0; }"),
            (Grammar::Cpp, "class A { public: int v = 1; };"),
            (Grammar::Go, "package main\nfunc main() { println(1) }"),
            (Grammar::Swift, "struct Rain { let count = 1 }"),
            (Grammar::Bash, "echo \"hello\"\n"),
            (Grammar::Json, "{\"key\": \"value\", \"n\": 123}"),
        ];
        for (grammar, code) in samples {
            let (_tree, spans) = engine
                .highlight_full(*grammar, code)
                .unwrap_or_else(|| panic!("failed to highlight {grammar:?}"));
            assert!(!spans.is_empty(), "expected spans for {grammar:?}");
        }
    }

    #[test]
    fn flatten_spans_handles_nested_multiline_and_keeps_disjoint_order() {
        let raw = vec![
            HighlightSpan {
                range: 0..50,
                rgb: colors::SYN_STRING,
            },
            HighlightSpan {
                range: 10..12,
                rgb: colors::SYN_BUILTIN,
            },
            HighlightSpan {
                range: 20..30,
                rgb: colors::SYN_EMBEDDED,
            },
            HighlightSpan {
                range: 22..26,
                rgb: colors::SYN_KEYWORD,
            },
        ];
        let flat = flatten_spans(raw);
        for w in flat.windows(2) {
            assert!(
                w[0].range.end <= w[1].range.start,
                "spans must be disjoint: {flat:?}"
            );
        }
        assert_eq!(flat.len(), 7);
        assert_eq!(
            flat[0],
            HighlightSpan {
                range: 0..10,
                rgb: colors::SYN_STRING
            }
        );
        assert_eq!(
            flat[1],
            HighlightSpan {
                range: 10..12,
                rgb: colors::SYN_BUILTIN
            }
        );
        assert_eq!(
            flat[2],
            HighlightSpan {
                range: 12..20,
                rgb: colors::SYN_STRING
            }
        );
        assert_eq!(
            flat[3],
            HighlightSpan {
                range: 20..22,
                rgb: colors::SYN_EMBEDDED
            }
        );
        assert_eq!(
            flat[4],
            HighlightSpan {
                range: 22..26,
                rgb: colors::SYN_KEYWORD
            }
        );
        assert_eq!(
            flat[5],
            HighlightSpan {
                range: 26..30,
                rgb: colors::SYN_EMBEDDED
            }
        );
        assert_eq!(
            flat[6],
            HighlightSpan {
                range: 30..50,
                rgb: colors::SYN_STRING
            }
        );
    }

    #[test]
    fn json_key_prefers_property_color_over_generic_string() {
        let mut engine = SyntaxEngine::new();
        let src = "{\"key\": \"val\"}";
        let (_, spans) = engine.highlight_full(Grammar::Json, src).unwrap();
        let key_span = spans
            .iter()
            .find(|s| &src[s.range.clone()] == "\"key\"")
            .unwrap();
        let val_span = spans
            .iter()
            .find(|s| &src[s.range.clone()] == "\"val\"")
            .unwrap();
        assert_eq!(key_span.rgb, colors::SYN_PROPERTY);
        assert_eq!(val_span.rgb, colors::SYN_STRING);
    }

    #[test]
    fn highlight_rope_matches_highlight_full_across_multi_chunk_utf8() {
        let mut engine = SyntaxEngine::new();
        let unit = "pub struct MyWidget { pub label: &'static str }\nfn greet() -> &'static str { \"中文高亮测试\" }\n";
        let large = unit.repeat(600); // ~53 KB -> guaranteed multiple ropey chunks
        let rope = Rope::from_str(&large);
        assert!(rope.chunks().count() > 1);

        let (_, full_spans) = engine.highlight_full(Grammar::Rust, &large).unwrap();
        let (_, rope_spans) = engine.highlight_rope(Grammar::Rust, &rope).unwrap();
        assert_eq!(rope_spans, full_spans);
    }
}
