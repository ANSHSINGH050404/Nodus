//! Lightweight, non-executing token colors for fenced examples. Ranges always
//! refer to the original line so that the editor can share them with Reading mode.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Keyword,
    Number,
    Type,
    Identifier,
    String,
    Comment,
    Punctuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    Plain,
    CLike,
    Python,
    Json,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    language: Language,
    in_comment: bool,
}

impl Code {
    pub fn new(info: &str) -> Self {
        let tag = info.split_whitespace().next().unwrap_or_default();
        let language = match tag.to_ascii_lowercase().as_str() {
            "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "rust" | "rs" | "c"
            | "cpp" | "c++" | "csharp" | "cs" | "go" | "java" | "kotlin" | "swift" => {
                Language::CLike
            }
            "python" | "py" => Language::Python,
            "json" => Language::Json,
            _ => Language::Plain,
        };
        Self {
            language,
            in_comment: false,
        }
    }

    pub fn line<'a>(
        &'a mut self,
        line: &'a str,
    ) -> impl Iterator<Item = (Range<usize>, Token)> + 'a {
        let mut start = 0;
        std::iter::from_fn(move || {
            let rest = &line[start..];
            let first = rest.chars().next()?;
            // Avoid generating thousands of tiny spans for minified data.
            let (len, token) = if self.language == Language::Plain || line.len() > 16 * 1024 {
                (rest.len(), Token::Plain)
            } else if self.in_comment
                || (self.language == Language::CLike && rest.starts_with("/*"))
            {
                let skip = if self.in_comment { 0 } else { 2 };
                let end = rest[skip..].find("*/");
                self.in_comment = end.is_none();
                (end.map_or(rest.len(), |i| skip + i + 2), Token::Comment)
            } else if (self.language == Language::CLike && rest.starts_with("//"))
                || (self.language == Language::Python && first == '#')
            {
                (rest.len(), Token::Comment)
            } else if matches!(first, '"' | '\'' | '`') {
                let mut escaped = false;
                let mut end = rest.len();
                for (i, ch) in rest.char_indices().skip(1) {
                    if !escaped && ch == first {
                        end = i + 1;
                        break;
                    }
                    escaped = !escaped && ch == '\\';
                }
                (end, Token::String)
            } else if first.is_ascii_digit() {
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '.'))
                    .unwrap_or(rest.len());
                (end, Token::Number)
            } else if first.is_alphabetic() || matches!(first, '_' | '$') {
                let end = rest
                    .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$'))
                    .unwrap_or(rest.len());
                let word = &rest[..end];
                let kind = match word {
                    "true" | "false" | "null" | "True" | "False" | "None" => Token::Number,
                    "as" | "async" | "await" | "break" | "case" | "catch" | "class" | "const"
                    | "continue" | "def" | "default" | "else" | "enum" | "export" | "fn"
                    | "for" | "from" | "func" | "function" | "if" | "impl" | "import" | "in"
                    | "interface" | "let" | "match" | "mod" | "mut" | "new" | "pub" | "public"
                    | "return" | "static" | "struct" | "switch" | "throw" | "trait" | "try"
                    | "type" | "use" | "var" | "while" | "with" | "yield" => Token::Keyword,
                    _ if first.is_ascii_uppercase() => Token::Type,
                    _ if rest[end..].starts_with('(') => Token::Keyword,
                    _ => Token::Identifier,
                };
                (end, kind)
            } else if first.is_whitespace() {
                (rest.len() - rest.trim_start().len(), Token::Punctuation)
            } else {
                (first.len_utf8(), Token::Punctuation)
            };
            let range = start..start + len;
            start += len;
            Some((range, token))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_reference_syntax_without_changing_bytes() {
        let text = r#"const Δ = new Backoff("é // \"🌙", 1000) // ok"#;
        let spans: Vec<_> = Code::new("TS title=demo")
            .line(text)
            .map(|(range, kind)| (&text[range], kind))
            .collect();
        assert_eq!(spans.iter().map(|s| s.0).collect::<String>(), text);
        assert!(spans.contains(&("const", Token::Keyword)));
        assert!(spans.contains(&("Δ", Token::Identifier)));
        assert!(spans.contains(&("Backoff", Token::Type)));
        assert!(spans.contains(&("1000", Token::Number)));
        assert_eq!(spans.last(), Some(&("// ok", Token::Comment)));
    }

    #[test]
    fn comments_cross_lines_and_unknown_languages_stay_plain() {
        let mut code = Code::new("rust");
        assert_eq!(code.line("/*").next(), Some((0..2, Token::Comment)));
        assert_eq!(code.line("*/let").last(), Some((2..5, Token::Keyword)));
        assert_eq!(
            Code::new("python").line("# hi").next(),
            Some((0..4, Token::Comment))
        );
        assert_eq!(
            Code::new("plain").line("let v").next(),
            Some((0..5, Token::Plain))
        );
    }
}
