use super::*;
use crate::resume::{ResumeBrief, ResumeKind, build_brief};

impl NodusRoot {
    pub fn open_resume(&mut self, _: &OpenResume, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            self.push_toast(
                ToastKind::Info,
                "Open a workspace to resume your thinking",
                cx,
            );
            return;
        };
        let mut texts = Vec::new();
        for tab in &self.open_tabs {
            if let Some(tab) = tab.note() {
                if let Some(editor) = &tab.editor {
                    let text = editor.read(cx).text().to_owned();
                    texts.push((tab.note.clone(), text));
                }
            }
        }
        let mut session = self.previous_session.clone();
        reconcile_session(&mut session, runtime.workspace.notes());
        if session.tabs.is_empty() && session.active.is_none() {
            session.tabs = self
                .open_tabs
                .iter()
                .filter_map(|tab| tab.note().map(|tab| tab.note.clone()))
                .collect();
            session.active = self.active_note().cloned();
        }
        let brief = build_brief(&runtime.index, &session, &texts);
        self.modal = Some(ModalKind::Resume { brief });
        self.modal_field = None;
        self.modal_subscription = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn resume_source(
        &mut self,
        note: NoteId,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_modal(window, cx);
        self.graph_open = false;
        self.split_active = false;
        self.split_primary = None;
        self.split_secondary = None;
        self.open_note(note.clone(), true, window, cx);
        if self.active_note() != Some(&note) {
            return;
        }
        if let Some(tab) = self
            .open_tabs
            .iter_mut()
            .filter_map(TabItem::note_mut)
            .find(|tab| tab.note == note)
        {
            tab.reading = false;
            tab.editor_mode = if self.live_preview {
                EditorMode::LivePreview
            } else {
                EditorMode::Source
            };
            if let Some(editor) = &tab.editor {
                editor.update(cx, |editor, cx| {
                    editor.reveal_line(line);
                    cx.notify();
                });
            }
        }
        self.focus_active_editor(window, cx);
        self.save_session_state();
        cx.notify();
    }

    pub(super) fn render_resume(&self, brief: &ResumeBrief, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let mut panel = self.panel_shell(
            "Resume my thinking",
            "Your saved working context, with evidence from your notes".into(),
            cx,
        );
        let Some(focus) = &brief.focus else {
            return panel.child(div().text_sm().text_color(theme.muted).child("Open a note to start. When you return to this workspace, your decisions, open questions, and next steps will be here.")).into_any_element();
        };
        let resume = brief.clone();
        let restore_notes = if self.previous_session.tabs.is_empty() {
            brief.context.clone()
        } else {
            self.previous_session.tabs.clone()
        };
        panel = panel.child(div().text_base().text_color(theme.fg).child(format!("Picking up: {}", focus.title())))
            .child(div().text_xs().text_color(theme.muted).child("Saved session context, or your current notes when no session is saved. Text includes unsaved edits."))
            .child(primary_button("resume-restore", "Restore working context", theme).on_click(cx.listener(move |this, _, window, cx| {
                this.dismiss_modal(window, cx);
                this.graph_open = false;
                this.split_active = false;
                this.split_primary = None;
                this.split_secondary = None;
                let existing = this.runtime.as_ref().map(|runtime| runtime.workspace.notes().to_vec()).unwrap_or_default();
                for note in &restore_notes {
                    if existing.contains(note) { this.open_note_internal(note.clone(), false, false, cx); }
                }
                if let Some(focus) = &resume.focus {
                    if existing.contains(focus) { this.open_note(focus.clone(), true, window, cx); }
                }
                this.save_session_state();
                this.focus_active_editor(window, cx);
                cx.notify();
            })))
            .child(div().text_xs().text_color(theme.muted).child("Reopens saved notes and focuses your last note. Your current tabs and edits stay open."));
        for (kind, title, empty) in [
            (
                ResumeKind::Decision,
                "Decisions and reasons",
                "No explicit decisions in this context. Use “Decision: … because …” or a Decisions heading.",
            ),
            (
                ResumeKind::Question,
                "Still unresolved",
                "No explicit questions. Use “Question: …” or an Open questions heading.",
            ),
            (
                ResumeKind::Task,
                "Next steps",
                "No next steps. Add an unchecked task, “Next: …”, or a Next steps heading.",
            ),
        ] {
            panel = panel.child(
                div()
                    .mt(px(9.0))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.fg)
                    .child(title),
            );
            let items: Vec<_> = brief
                .items
                .iter()
                .filter(|item| item.kind == kind)
                .collect();
            if items.is_empty() {
                panel = panel.child(div().text_xs().text_color(theme.muted).child(empty));
            }
            for (index, item) in items.into_iter().enumerate() {
                let note = item.note.clone();
                let line = item.line;
                let id = format!("resume-{kind:?}-{index}");
                let label = format!("{}\n{} · line {}", item.text, item.note, line + 1);
                panel = panel.child(
                    secondary_button(SharedString::from(id), label, theme)
                        .w_full()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.resume_source(note.clone(), line, window, cx)
                        })),
                );
            }
        }
        for (title, notes) in [
            ("Working notes", &brief.context),
            ("Connected notes", &brief.related),
        ] {
            if notes.is_empty() {
                continue;
            }
            panel = panel.child(
                div()
                    .mt(px(9.0))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.fg)
                    .child(title),
            );
            for (index, note) in notes.iter().enumerate() {
                let note = note.clone();
                panel = panel.child(
                    secondary_button(
                        SharedString::from(format!("resume-{title}-{index}")),
                        note.to_string(),
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.resume_source(note.clone(), 0, window, cx)
                    })),
                );
            }
        }
        panel.child(div().mt(px(6.0)).text_xs().text_color(theme.muted).child("Showing up to 8 entries per section from 12 working notes and 6 connected notes. All processing stays on this device.")).into_any_element()
    }
}
