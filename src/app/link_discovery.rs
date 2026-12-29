use super::*;
use crate::backlinks::{UnlinkedMention, link_mention};

impl NodusRoot {
    pub(super) fn show_link_discovery(
        &mut self,
        note: NoteId,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let links = runtime.index.links().clone();
        let revision = runtime.index.links_revision();
        let workspace = runtime.workspace.root().to_path_buf();
        self.link_mentions_generation = self.link_mentions_generation.wrapping_add(1);
        let generation = self.link_mentions_generation;
        self.link_mentions.clear();
        self.link_mentions_pending = true;
        self.modal = Some(ModalKind::LinkDiscovery { note: note.clone() });
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let mentions = cx
                .background_executor()
                .spawn(async move { links.unlinked_mentions(&note) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.link_mentions_generation != generation {
                    return;
                }
                if this.runtime.as_ref().is_none_or(|runtime| {
                    runtime.workspace.root() != workspace
                        || runtime.index.links_revision() != revision
                }) {
                    this.link_mentions_pending = false;
                    cx.notify();
                    return;
                }
                this.link_mentions = mentions;
                this.link_mentions_pending = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_link_discovery(
        &self,
        note: &NoteId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let backlinks = self
            .runtime
            .as_ref()
            .map(|rt| rt.index.links().backlinks(note).to_vec())
            .unwrap_or_default();
        let mut card = div()
            .id("link-discovery")
            .w(px(650.0))
            .max_h(px(600.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .rounded(px(crate::app::theme::PANEL_RADIUS))
            .bg(theme.overlay)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_lg()
                    .text_color(theme.fg)
                    .child(format!("Connections · {}", note.title())),
            )
            .child(div().text_sm().text_color(theme.muted).child("Backlinks"));
        if backlinks.is_empty() {
            card = card.child(
                div()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No backlinks yet."),
            );
        }
        for (index, backlink) in backlinks.into_iter().enumerate() {
            let source = backlink.source.clone();
            let line = backlink.line;
            card = card.child(
                div()
                    .id(("connection-backlink", index))
                    .p(px(9.0))
                    .rounded(px(5.0))
                    .bg(theme.surface)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.surface_hover))
                    .child(div().text_sm().text_color(theme.link).child(format!(
                        "{} · line {}",
                        source,
                        line + 1
                    )))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted)
                            .child(backlink.snippet),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_connection_source(source.clone(), line, window, cx)
                    })),
            );
        }
        card = card.child(
            div()
                .text_sm()
                .text_color(theme.muted)
                .child("Unlinked mentions"),
        );
        if self.link_mentions_pending {
            card = card.child(div().text_sm().child("Finding mentions…"));
        } else if self.link_mentions.is_empty() {
            card = card.child(
                div()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No unlinked mentions found. Save edited notes before refreshing."),
            );
        }
        for (index, mention) in self.link_mentions.iter().take(200).enumerate() {
            let source = mention.source.clone();
            let line = mention.line;
            let selected = mention.clone();
            let target = note.clone();
            card = card.child(
                div()
                    .p(px(9.0))
                    .rounded(px(5.0))
                    .bg(theme.surface)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        secondary_button(
                            ("mention-source", index),
                            format!("{} · line {}", source, line + 1),
                            theme,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.open_connection_source(source.clone(), line, window, cx)
                            },
                        )),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted)
                            .child(mention.snippet.clone()),
                    )
                    .child(
                        secondary_button(("mention-link", index), "Preview link", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.modal = Some(ModalKind::MentionDestination {
                                    note: target.clone(),
                                    mention: selected.clone(),
                                });
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        let refresh_note = note.clone();
        card.child(
            secondary_button("connections-refresh", "Refresh", theme).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.show_link_discovery(refresh_note.clone(), window, cx)
                },
            )),
        )
        .child(
            secondary_button("connections-close", "Close", theme)
                .on_click(cx.listener(|this, _, window, cx| this.dismiss_modal(window, cx))),
        )
        .into_any_element()
    }

    fn open_connection_source(
        &mut self,
        source: NoteId,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_modal(window, cx);
        self.graph_open = false;
        let reading = self
            .active_tab_item()
            .and_then(|tab| tab.note())
            .is_some_and(|tab| tab.reading);
        self.open_note_then(
            source.clone(),
            reading,
            true,
            window,
            cx,
            move |this, _, cx| {
                if let Some(editor) = this.open_tabs.iter().find_map(|tab| match tab {
                    TabItem::Note(tab) if tab.note == source => tab.editor.clone(),
                    _ => None,
                }) {
                    editor.update(cx, |editor, cx| {
                        editor.scroll_to_line(line);
                        cx.notify();
                    });
                }
            },
        );
    }

    pub(super) fn render_mention_destination(
        &self,
        note: &NoteId,
        mention: &UnlinkedMention,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let mut card = div()
            .w(px(590.0))
            .p(px(20.0))
            .rounded(px(crate::app::theme::PANEL_RADIUS))
            .bg(theme.overlay)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_lg()
                    .text_color(theme.fg)
                    .child("Link this mention"),
            )
            .child(div().text_sm().text_color(theme.muted).child(format!(
                "{} · line {}",
                mention.source,
                mention.line + 1
            )))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.fg)
                    .child(mention.snippet.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("Choose the destination. The visible text stays the same."),
            );
        for (index, destination) in mention.candidates.iter().enumerate() {
            let destination = destination.clone();
            let preview = format!(
                "[[{}|{}]]",
                destination.as_path().with_extension("").display(),
                mention.text
            );
            let mention = mention.clone();
            let target = note.clone();
            card = card.child(
                secondary_button(("mention-destination", index), preview, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.convert_mention(
                            target.clone(),
                            mention.clone(),
                            destination.clone(),
                            cx,
                        )
                    }),
                ),
            );
        }
        let note = note.clone();
        card.child(
            secondary_button("mention-cancel", "Back", theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.modal = Some(ModalKind::LinkDiscovery { note: note.clone() });
                    cx.notify();
                },
            )),
        )
        .into_any_element()
    }

    fn convert_mention(
        &mut self,
        target: NoteId,
        mention: UnlinkedMention,
        destination: NoteId,
        cx: &mut Context<Self>,
    ) {
        if self.link_mentions_pending {
            return;
        }
        let Some(runtime) = &self.runtime else {
            return;
        };
        if self.open_tabs.iter().any(|tab| matches!(tab, TabItem::Note(tab) if tab.note == mention.source && tab.editor.as_ref().is_some_and(|editor| editor.read(cx).is_dirty()))) {
            self.push_toast(ToastKind::Error,"Save the source note and refresh mentions before linking.",cx);return;
        }
        let root = runtime.workspace.root().to_path_buf();
        let workspace = root.clone();
        let history = runtime.history.clone();
        let lease = runtime.lease.clone();
        let source = mention.source.clone();
        self.link_mentions_pending = true;
        let generation = self.link_mentions_generation;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let result: anyhow::Result<String> = cx
                .background_executor()
                .spawn(async move {
                    let path = crate::workspace::safe_join(&root, mention.source.as_path())?;
                    let destination_path =
                        crate::workspace::safe_join(&root, destination.as_path())?;
                    if !destination_path.is_file() {
                        anyhow::bail!("The destination note no longer exists. Refresh mentions.");
                    }
                    let current = read_note(&path)?;
                    let updated = link_mention(&current, &mention, &destination)?;
                    history.capture_before_write(&mention.source, &current)?;
                    if read_note(&path)? != current {
                        anyhow::bail!("Source changed while linking. Refresh mentions.");
                    }
                    write_note_if_unchanged(
                        &root,
                        &mention.source,
                        &updated,
                        content_revision(&current),
                    )?;
                    Ok(updated)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.link_mentions_generation != generation
                    || this
                        .runtime
                        .as_ref()
                        .is_none_or(|runtime| runtime.workspace.root() != workspace)
                {
                    return;
                }
                this.link_mentions_pending = false;
                match result {
                    Ok(updated) => {
                        if let Some(runtime) = &mut this.runtime {
                            runtime.update_note(source.clone(), &updated);
                        }
                        for tab in &mut this.open_tabs {
                            if let TabItem::Note(tab) = tab {
                                if tab.note == source {
                                    if let Some(editor) = &tab.editor {
                                        let clean = !editor.read(cx).is_dirty();
                                        editor.update(cx, |editor, cx| {
                                            if clean {
                                                editor.reload(updated.clone());
                                                editor.mark_saved();
                                                cx.notify();
                                            }
                                        });
                                        if clean {
                                            tab.disk_revision = content_revision(&updated);
                                            tab.disk_mtime =
                                                modified_time(&source.to_absolute(&workspace));
                                        }
                                    }
                                }
                            }
                        }
                        this.link_mentions
                            .retain(|mention| mention.source != source);
                        this.modal = Some(ModalKind::LinkDiscovery { note: target });
                        this.push_toast(
                            ToastKind::Success,
                            "WikiLink added. Refresh to find remaining mentions in this note.",
                            cx,
                        );
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not add link: {error}"),
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
