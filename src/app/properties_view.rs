use super::*;
use crate::project_views::{PropertyValue, edit_property, parse_properties};
use sha2::{Digest, Sha256};

impl NodusRoot {
    pub(super) fn show_properties(
        &mut self,
        note: NoteId,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.property_busy {
            return;
        }
        if self
            .editor_for_tab_key(&TabKey::Note(note.clone()))
            .is_some()
            && !self.save_note(&note, cx)
        {
            return;
        }
        let Some((root, lease)) = self
            .runtime
            .as_ref()
            .map(|r| (r.workspace.root().to_path_buf(), r.lease.clone()))
        else {
            return;
        };
        self.property_note = Some(note.clone());
        self.property_source.clear();
        self.property_busy = true;
        self.property_generation = self.property_generation.wrapping_add(1);
        let generation = self.property_generation;
        self.property_key_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.property_value_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.modal = Some(ModalKind::Properties { note: note.clone() });
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let workroot = root.clone();
            let worknote = note.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    read_note(&crate::workspace::safe_join(&workroot, worknote.as_path())?)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.property_generation != generation
                    || this.property_note.as_ref() != Some(&note)
                    || this
                        .runtime
                        .as_ref()
                        .is_none_or(|r| r.workspace.root() != root)
                {
                    return;
                }
                this.property_busy = false;
                match result {
                    Ok(text) => this.property_source = text,
                    Err(error) => {
                        this.property_note = None;
                        this.push_toast(
                            ToastKind::Error,
                            format!("Could not load properties: {error}"),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn render_properties(&self, note: &NoteId, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = self.panel_shell(
            "Note properties",
            format!(
                "{} - top-level text, numbers, booleans, and simple lists",
                note
            ),
            cx,
        );
        if self.property_busy {
            return panel
                .child(div().text_sm().child("Loading or saving properties..."))
                .into_any_element();
        }
        if self.property_note.as_ref() != Some(note) {
            return panel
                .child(
                    div()
                        .text_sm()
                        .child("Could not load this note. Close and reopen Properties."),
                )
                .into_any_element();
        }
        let properties = parse_properties(&self.property_source);
        if properties.is_empty() {
            panel = panel.child(
                div()
                    .text_sm()
                    .text_color(self.theme.muted)
                    .child("No supported properties yet. Add a property below."),
            );
        }
        for (index, (key, value)) in properties.iter().enumerate() {
            let select_key = key.clone();
            let select_value = property_input_value(value);
            let remove_key = key.clone();
            panel = panel.child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(
                        secondary_button(
                            ("property-select", index),
                            format!("{key}: {}", property_input_value(value)),
                            self.theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.property_key_field.update(cx, |field, cx| {
                                field.set_text(select_key.clone(), false, cx)
                            });
                            this.property_value_field.update(cx, |field, cx| {
                                field.set_text(select_value.clone(), false, cx)
                            });
                        })),
                    )
                    .child(
                        secondary_button(("property-remove", index), "Remove", self.theme)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.apply_property_change(remove_key.clone(), None, cx)
                            })),
                    ),
            );
        }
        panel.child(div().text_xs().text_color(self.theme.muted).child("Property name"))
            .child(self.property_key_field.clone())
            .child(div().text_xs().text_color(self.theme.muted).child("Value - e.g. active, 12, true, [work, personal]"))
            .child(self.property_value_field.clone())
            .child(primary_button("property-save","Add or update property",self.theme).on_click(cx.listener(|this,_,_,cx|{let key=this.property_key_field.read(cx).text().trim().to_owned();let value=this.property_value_field.read(cx).text().trim().to_owned();this.apply_property_change(key,Some(value),cx);})))
            .child(div().text_xs().text_color(self.theme.muted).child("Unrelated YAML, comments, and note content are preserved. Complex target properties must be edited in Source mode."))
            .into_any_element()
    }
    fn apply_property_change(
        &mut self,
        key: String,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.property_busy {
            return;
        }
        let Some(note) = self.property_note.clone() else {
            return;
        };
        let Some(runtime) = &self.runtime else {
            return;
        };
        if self
            .editor_for_tab_key(&TabKey::Note(note.clone()))
            .is_some_and(|editor| editor.read(cx).is_dirty())
        {
            self.push_toast(
                ToastKind::Error,
                "Save the note and reopen Properties before editing.",
                cx,
            );
            return;
        }
        let root = runtime.workspace.root().to_path_buf();
        let history = runtime.history.clone();
        let lease = runtime.lease.clone();
        let expected = self.property_source.clone();
        let revision: [u8; 32] = Sha256::digest(expected.as_bytes()).into();
        let updated = match edit_property(&expected, &revision, &key, value.as_deref()) {
            Ok(text) => text,
            Err(error) => {
                self.push_toast(ToastKind::Error, error.to_string(), cx);
                return;
            }
        };
        self.property_busy = true;
        self.property_generation = self.property_generation.wrapping_add(1);
        let generation = self.property_generation;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let _lease = lease;
            let workroot = root.clone();
            let worknote = note.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = crate::workspace::safe_join(&workroot, worknote.as_path())?;
                    anyhow::ensure!(
                        read_note(&path)? == expected,
                        "The note changed. Reopen Properties before editing"
                    );
                    history.capture_before_write(&worknote, &expected)?;
                    anyhow::ensure!(
                        read_note(&path)? == expected,
                        "The note changed while saving properties"
                    );
                    write_note_if_unchanged(
                        &workroot,
                        &worknote,
                        &updated,
                        content_revision(&expected),
                    )?;
                    Ok::<_, anyhow::Error>((updated, modified_time(&path)))
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.property_generation != generation
                    || this
                        .runtime
                        .as_ref()
                        .is_none_or(|r| r.workspace.root() != root)
                {
                    return;
                }
                this.property_busy = false;
                match result {
                    Ok((updated, mtime)) => {
                        if let Some(runtime) = &mut this.runtime {
                            runtime.update_note(note.clone(), &updated);
                        }
                        for tab in &mut this.open_tabs {
                            if let TabItem::Note(tab) = tab {
                                if tab.note == note {
                                    if let Some(editor) = &tab.editor {
                                        if editor.read(cx).is_dirty() {
                                            tab.conflict = Some(ConflictState {
                                                disk_text: updated.clone(),
                                            });
                                        } else {
                                            editor.update(cx, |editor, cx| {
                                                editor.reload(updated.clone());
                                                editor.mark_saved();
                                                cx.notify();
                                            });
                                            tab.disk_revision = content_revision(&updated);
                                            tab.disk_mtime = mtime;
                                            tab.conflict = None;
                                        }
                                    }
                                }
                            }
                        }
                        if this.property_note.as_ref() == Some(&note) {
                            this.property_source = updated;
                        }
                        this.project_board = None;
                        this.push_toast(ToastKind::Success, "Property saved", cx);
                    }
                    Err(error) => this.push_toast(
                        ToastKind::Error,
                        format!("Could not save property: {error}"),
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
fn property_input_value(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Text(text) => format!("\"{text}\""),
        PropertyValue::Number(value) => value.to_string(),
        PropertyValue::Bool(value) => value.to_string(),
        PropertyValue::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(property_input_value)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
