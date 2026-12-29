//! Bounded boolean query parsing. Adjacency binds tighter than OR; quoted
//! operators remain ordinary terms. Incomplete groups remain useful while typing.
use super::{Document, NoteId, SearchQuery};

pub(super) enum Expression {
    Atom(Box<SearchQuery>),
    All(Vec<Self>),
    Any(Vec<Self>),
}

impl Expression {
    pub fn parse(input: &str) -> Option<Self> {
        let mut tokens = Vec::new();
        let mut token = String::new();
        let mut quoted = false;
        for ch in input.chars() {
            match ch {
                '"' => {
                    quoted = !quoted;
                    token.push(ch);
                }
                '(' | ')' if !quoted => {
                    if !token.is_empty() {
                        tokens.push(std::mem::take(&mut token));
                    }
                    tokens.push(ch.to_string());
                }
                ch if ch.is_whitespace() && !quoted => {
                    if !token.is_empty() {
                        tokens.push(std::mem::take(&mut token));
                    }
                }
                ch => token.push(ch),
            }
        }
        if !token.is_empty() {
            tokens.push(token);
        }
        if !tokens
            .iter()
            .any(|token| matches!(token.as_str(), "OR" | "(" | ")"))
        {
            return None;
        }
        // Avoid unbounded recursion or work from a pasted query.
        if tokens.len() > 512 {
            return Some(Self::Any(Vec::new()));
        }
        Some(parse_group(&tokens, &mut 0, 0))
    }

    pub fn resolve(&self, note: &NoteId, doc: &Document) -> Option<SearchQuery> {
        match self {
            Self::Atom(query) => query.rank(note, doc).map(|_| (**query).clone()),
            Self::All(children) => {
                if children.is_empty() {
                    return None;
                }
                let mut query = SearchQuery::default();
                for child in children {
                    query.extend(child.resolve(note, doc)?);
                }
                Some(query)
            }
            Self::Any(children) => children
                .iter()
                .filter_map(|child| child.resolve(note, doc))
                .max_by_key(|query| query.rank(note, doc).map(|rank| rank.0)),
        }
    }
}

fn parse_group(tokens: &[String], position: &mut usize, depth: usize) -> Expression {
    if depth >= 64 {
        *position = tokens.len();
        return Expression::Any(Vec::new());
    }
    let mut alternatives = Vec::new();
    let mut required = Vec::new();
    let mut words = Vec::new();
    let flush = |words: &mut Vec<String>, required: &mut Vec<Expression>| {
        if !words.is_empty() {
            required.push(Expression::Atom(Box::new(SearchQuery::parse(
                &words.join(" "),
            ))));
            words.clear();
        }
    };
    while let Some(token) = tokens.get(*position) {
        *position += 1;
        match token.as_str() {
            "(" => {
                flush(&mut words, &mut required);
                required.push(parse_group(tokens, position, depth + 1));
            }
            ")" if depth > 0 => break,
            ")" => {}
            "OR" => {
                flush(&mut words, &mut required);
                if !required.is_empty() {
                    alternatives.push(Expression::All(std::mem::take(&mut required)));
                }
            }
            _ => words.push(token.clone()),
        }
    }
    flush(&mut words, &mut required);
    if !required.is_empty() {
        alternatives.push(Expression::All(required));
    }
    Expression::Any(alternatives)
}
