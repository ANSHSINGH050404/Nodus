use std::ops::Range;

use anyhow::{Result, bail};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use sha2::{Digest, Sha256};

use crate::{markdown::extract_wikilinks, notes::NoteId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlinkedMention {
    pub source: NoteId,
    pub line: usize,
    pub range: Range<usize>,
    pub text: String,
    pub snippet: String,
    pub candidates: Vec<NoteId>,
    expected_source: [u8; 32],
}

pub(super) fn find_mentions(
    source: &NoteId,
    markdown: &str,
    title: &str,
    candidates: &[NoteId],
) -> Vec<UnlinkedMention> {
    if title.is_empty() {
        return Vec::new();
    }
    let excluded: Vec<_> = extract_wikilinks(markdown)
        .into_iter()
        .map(|link| link.range)
        .collect();
    let mut options = Options::empty();
    options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    options.insert(Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS);
    let mut suppressed = 0usize;
    let mut result = Vec::new();
    let expected_source = Sha256::digest(markdown.as_bytes()).into();
    let folded_title = title.to_lowercase();
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Start(
                Tag::Link { .. } | Tag::Image { .. } | Tag::CodeBlock(_) | Tag::MetadataBlock(_),
            ) => suppressed += 1,
            Event::End(
                TagEnd::Link | TagEnd::Image | TagEnd::CodeBlock | TagEnd::MetadataBlock(_),
            ) => suppressed = suppressed.saturating_sub(1),
            Event::Text(_) if suppressed == 0 => {
                let raw = &markdown[range.clone()];
                // Match on original boundaries so Unicode folding never becomes a source offset.
                for (start, _) in raw.char_indices() {
                    if raw[..start].chars().next_back().is_some_and(word_char) {
                        continue;
                    }
                    let mut folded = String::new();
                    for (offset, ch) in raw[start..].char_indices() {
                        folded.extend(ch.to_lowercase());
                        if folded.len() > folded_title.len() {
                            break;
                        }
                        if folded != folded_title {
                            continue;
                        }
                        let end = start + offset + ch.len_utf8();
                        if raw[end..].chars().next().is_some_and(word_char) {
                            break;
                        }
                        let absolute = range.start + start..range.start + end;
                        if excluded
                            .iter()
                            .any(|other| absolute.start < other.end && absolute.end > other.start)
                        {
                            break;
                        }
                        let line = markdown[..absolute.start]
                            .bytes()
                            .filter(|b| *b == b'\n')
                            .count();
                        let snippet = markdown
                            .lines()
                            .nth(line)
                            .unwrap_or_default()
                            .trim()
                            .chars()
                            .take(220)
                            .collect();
                        result.push(UnlinkedMention {
                            source: source.clone(),
                            line,
                            text: markdown[absolute.clone()].to_string(),
                            range: absolute,
                            snippet,
                            candidates: candidates.to_vec(),
                            expected_source,
                        });
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    result
}

fn word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Replace a previewed mention only if the complete source is still unchanged.
pub fn link_mention(
    markdown: &str,
    mention: &UnlinkedMention,
    destination: &NoteId,
) -> Result<String> {
    if <[u8; 32]>::from(Sha256::digest(markdown.as_bytes())) != mention.expected_source
        || markdown.get(mention.range.clone()) != Some(mention.text.as_str())
    {
        bail!(
            "This note changed after the mention was found. Refresh the mentions before linking."
        );
    }
    if !mention.candidates.contains(destination) {
        bail!("Choose one of the suggested destination notes.");
    }
    let path = destination
        .as_path()
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    if path.contains(['[', ']', '|', '#', '\n', '\r'])
        || mention.text.contains(['[', ']', '|', '\n', '\r'])
    {
        bail!("The note name cannot be represented as a WikiLink.");
    }
    let mut output = markdown.to_string();
    output.replace_range(
        mention.range.clone(),
        &format!("[[{path}|{}]]", mention.text),
    );
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }
    #[test]
    fn finds_original_unicode_ranges_and_skips_linked_code_and_metadata() {
        let text = "---\ntitle: Café\n---\nCafé and CAFÉ. `Café` [[Café]] [Café](target)\n```\nCafé\n```\nCaféteria";
        let target = note("Café.md");
        let found = find_mentions(
            &note("Source.md"),
            text,
            "Café",
            std::slice::from_ref(&target),
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].line, 3);
        assert_eq!(&text[found[1].range.clone()], "CAFÉ");
        let converted = link_mention(text, &found[1], &target).unwrap();
        assert!(converted.contains("[[Café|CAFÉ]]"));
        assert!(link_mention(&format!("{text}!"), &found[1], &target).is_err());
        assert!(link_mention(text, &found[1], &note("Other.md")).is_err());
    }
    #[test]
    fn retains_ambiguous_destinations() {
        let candidates = vec![note("A/Plan.md"), note("B/Plan.md")];
        let found = find_mentions(&note("Source.md"), "Plan ahead", "Plan", &candidates);
        assert_eq!(found[0].candidates, candidates);
        assert!(
            link_mention("Plan ahead", &found[0], &candidates[1])
                .unwrap()
                .contains("[[B/Plan|Plan]]")
        );
    }
}
