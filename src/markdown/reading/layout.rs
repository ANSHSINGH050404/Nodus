//! Prefix resource budgets let virtual rows render in any order without
//! restarting the document's math allowance for each visible block.
use super::{Block, Inline, ReadingDocument, resolve_note_embed};
use crate::{backlinks::LinkIndex, notes::NoteId};

pub(crate) fn math_prefixes(
    document: &ReadingDocument,
    links: &LinkIndex,
    note: &NoteId,
    limit: usize,
) -> Vec<usize> {
    let mut budget = Budget {
        count: 0,
        limit,
        embeds: 0,
        links,
        stack: vec![note.clone()],
    };
    document
        .blocks
        .iter()
        .map(|block| {
            let start = budget.count;
            budget.block(block);
            start
        })
        .collect()
}

struct Budget<'a> {
    count: usize,
    limit: usize,
    embeds: usize,
    links: &'a LinkIndex,
    stack: Vec<NoteId>,
}
impl Budget<'_> {
    fn spans(&mut self, spans: &[Inline]) {
        for span in spans {
            if self.count >= self.limit {
                break;
            }
            if span.style.math.is_some() {
                self.count += 1;
            } else if let Some(embed) = &span.style.note_embed {
                if let crate::backlinks::LinkResolution::Note(note) =
                    self.links.resolve(&embed.target)
                    && self
                        .links
                        .source(&note)
                        .is_some_and(|source| !source.contains('$') && !source.contains("![["))
                {
                    continue;
                }
                // Also bound analysis of embed trees containing no math.
                if self.embeds >= 128 {
                    self.count = self.limit;
                    break;
                }
                self.embeds += 1;
                if let Ok(resolved) = resolve_note_embed(
                    embed,
                    &self.stack,
                    |target| self.links.resolve(target),
                    |note| self.links.source(note).map(str::to_owned),
                ) {
                    self.stack.push(resolved.note);
                    for block in &resolved.document.blocks {
                        self.block(block);
                    }
                    self.stack.pop();
                }
            }
        }
    }
    fn block(&mut self, block: &Block) {
        if self.count >= self.limit {
            return;
        }
        match block {
            Block::Math(_) => self.count += 1,
            Block::Paragraph(spans) | Block::Heading { content: spans, .. } => self.spans(spans),
            Block::Callout { title, blocks, .. } => {
                self.spans(title);
                for block in blocks {
                    self.block(block);
                }
            }
            Block::Quote(blocks) => {
                for block in blocks {
                    self.block(block);
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    for block in &item.blocks {
                        self.block(block);
                    }
                }
            }
            Block::Table { head, rows, .. } => {
                for row in std::iter::once(head).chain(rows.iter()) {
                    for cell in row {
                        self.spans(cell);
                    }
                }
            }
            Block::Code { .. } | Block::Rule | Block::Html(_) => {}
        }
        self.count = self.count.min(self.limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math_budget_is_independent_of_virtual_render_order_and_counts_embeds() {
        let host = NoteId::parse("Host.md").unwrap();
        let child = NoteId::parse("Child.md").unwrap();
        let mut links = LinkIndex::new();
        links.insert(child, "$x$ and $y$");
        links.finish_build();
        let document = super::super::parse("$a$\n\n![[Child]]\n\n$b$\n\n$c$");
        let starts = math_prefixes(&document, &links, &host, 3);
        assert_eq!(starts, [0, 1, 3, 3]);
    }
}
