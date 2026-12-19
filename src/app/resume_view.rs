use super::*;
use crate::resume::{ResumeBrief, ResumeKind, build_from_sources};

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
        let root = runtime.workspace.root().to_path_buf();
        let index_revision = runtime.index.links_revision();
        // Indexed source snapshots share text rather than copying the workspace.
        let mut sources: std::collections::BTreeMap<_, _> =
            runtime.index.note_texts().iter().cloned().collect();
        let mut revisions = Vec::new();
        for tab in self.open_tabs.iter().filter_map(TabItem::note) {
            if let Some(editor) = &tab.editor {
                let editor = editor.read(cx);
                revisions.push((tab.note.clone(), editor.revision()));
                // Unsaved non-working notes may also change backlink relationships.
                if editor.is_dirty() {
                    sources.insert(tab.note.clone(), std::sync::Arc::from(editor.text()));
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
        self.resume_request = self.resume_request.wrapping_add(1);
        let request = self.resume_request;
        self.modal = Some(ModalKind::ResumeLoading { request });
        self.modal_field = None;
        self.modal_subscription = None;
        window.focus(&self.focus_handle);
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let brief = cx.background_executor().spawn(async move {
                build_from_sources(sources, &session)
            }).await;
            let _ = weak.update(cx, |this, cx| {
                // Never replace a dismissed/newer panel or a different workspace.
                if !matches!(this.modal, Some(ModalKind::ResumeLoading { request: active }) if active == request)
                    || this.runtime.as_ref().is_none_or(|runtime| runtime.workspace.root() != root) {
                    return;
                }
                let current_revisions: Vec<_> = this.open_tabs.iter().filter_map(TabItem::note)
                    .filter_map(|tab| tab.editor.as_ref().map(|editor| (tab.note.clone(), editor.read(cx).revision())))
                    .collect();
                let unchanged = this.runtime.as_ref().is_some_and(|runtime| runtime.index.links_revision() == index_revision)
                    && current_revisions == revisions;
                this.modal = Some(if unchanged { ModalKind::Resume { brief } } else { ModalKind::ResumeChanged });
                cx.notify();
            });
        }).detach();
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
        self.pane_tabs.unsplit();
        self.open_note_then(
            note.clone(),
            false,
            true,
            window,
            cx,
            move |this, window, cx| {
                if this.active_note() != Some(&note) {
                    return;
                }
                if let Some(tab) = this
                    .open_tabs
                    .iter_mut()
                    .filter_map(TabItem::note_mut)
                    .find(|tab| tab.note == note)
                {
                    tab.reading = false;
                    tab.editor_mode = if this.live_preview {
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
                this.focus_active_editor(window, cx);
                this.save_session_state(cx);
                cx.notify();
            },
        );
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
                this.pane_tabs.unsplit();
                let existing = this.runtime.as_ref().map(|runtime| runtime.workspace.notes().to_vec()).unwrap_or_default();
                for note in &restore_notes {
                    if existing.contains(note) { this.open_note_internal(note.clone(), false, false, cx); }
                }
                if let Some(focus) = &resume.focus {
                    if existing.contains(focus) { this.open_note(focus.clone(), true, window, cx); }
                }
                this.save_session_state(cx);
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
