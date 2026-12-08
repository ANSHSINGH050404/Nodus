//! Command palette — searchable, keyboard-driven list of app commands.
//!
//! The palette reuses the Quick Switcher interaction pattern: a text field
//! filters the list, Up/Down move the selection, Enter runs the highlighted
//! command, and Escape closes. Command dispatch lives here so the root view only
//! wires the action and renders the modal.

use super::*;
use gpui::{AnyElement, Context, KeyDownEvent, Window, div, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Resume,
    Settings,
    Bookmarks,
    Backups,
    Properties,
    NewNote,
    NewFolder,
    ReportProblem,
    Diagnostics,
    Recovery,
    DailyNotes,
    LinkDiscovery,
    DailyNote,
    SearchWorkspace,
    WorkspaceHealth,
    ProjectBoard,
    QuickCapture,
    History,
    Template,
    DeveloperWorkspace,
    CaptureCode,
    Save,
    Sync,
    ToggleGraph,
    ToggleReading,
    FindInNote,
    ReplaceInNote,
}

impl Command {
    pub(super) const ALL: [Command; 27] = [
        Command::Resume,
        Command::Settings,
        Command::Bookmarks,
        Command::Backups,
        Command::Properties,
        Command::NewNote,
        Command::NewFolder,
        Command::ReportProblem,
        Command::Diagnostics,
        Command::Recovery,
        Command::DailyNotes,
        Command::LinkDiscovery,
        Command::DailyNote,
        Command::SearchWorkspace,
        Command::WorkspaceHealth,
        Command::ProjectBoard,
        Command::QuickCapture,
        Command::History,
        Command::Template,
        Command::DeveloperWorkspace,
        Command::CaptureCode,
        Command::Save,
        Command::Sync,
        Command::ToggleGraph,
        Command::ToggleReading,
        Command::FindInNote,
        Command::ReplaceInNote,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Command::Resume => "Resume my thinking",
            Command::Settings => "Settings and Preferences",
            Command::Bookmarks => "Bookmarks and Saved Searches",
            Command::Backups => "Workspace Backups",
            Command::Properties => "Edit Note Properties",
            Command::NewNote => "Create a new note",
            Command::NewFolder => "Create a new folder",
            Command::ReportProblem => "Report a problem",
            Command::Diagnostics => "Open local diagnostics folder",
            Command::Recovery => "Recovery and Trash",
            Command::DailyNotes => "Daily Notes and Tasks",
            Command::LinkDiscovery => "Backlinks and Unlinked Mentions",
            Command::DailyNote => "Open today's daily note",
            Command::SearchWorkspace => "Search workspace",
            Command::WorkspaceHealth => "Check Workspace Health",
            Command::ProjectBoard => "Open Project Board",
            Command::QuickCapture => "Quick Capture",
            Command::History => "Version History",
            Command::Template => "Create from Template",
            Command::DeveloperWorkspace => "Open Developer Workspace",
            Command::CaptureCode => "Capture Code Range",
            Command::Save => "Save Note",
            Command::Sync => "Sync Git Workspace",
            Command::ToggleGraph => "Toggle graph view",
            Command::ToggleReading => "Toggle reading mode",
            Command::FindInNote => "Find in note",
            Command::ReplaceInNote => "Find and replace in note",
        }
    }

    /// Commands that require an open workspace.
    fn needs_workspace(self) -> bool {
        !matches!(
            self,
            Command::Settings
                | Command::ReportProblem
                | Command::Diagnostics
                | Command::Resume
                | Command::Backups
                | Command::Bookmarks
        )
    }
}

/// Filter the command list with the same fuzzy matching used by Quick Switcher.
pub(super) fn matching_commands(filter: &str) -> Vec<Command> {
    Command::ALL
        .iter()
        .copied()
        .filter(|command| quick_switcher::fuzzy_match(filter, command.label()))
        .collect()
}

fn clamped_selected(len: usize, selected: usize) -> usize {
    selected.min(len.saturating_sub(1))
}

/// Render the command palette modal content.
pub(super) fn render(root: &NodusRoot, cx: &mut Context<NodusRoot>) -> AnyElement {
    let matching = matching_commands(&root.command_filter);
    let selected = clamped_selected(matching.len(), root.command_selected);

    div()
        .id("command-palette")
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            let count = matching_commands(&this.command_filter).len();
            match event.keystroke.key.as_str() {
                "down" => {
                    this.command_selected =
                        quick_switcher::next_selection(this.command_selected, count, true)
                }
                "up" => {
                    this.command_selected =
                        quick_switcher::next_selection(this.command_selected, count, false)
                }
                _ => return,
            }
            this.command_scroll.scroll_to_item(this.command_selected);
            cx.stop_propagation();
            cx.notify();
        }))
        .w(px(460.0))
        .p(px(14.0))
        .rounded(px(9.0))
        .bg(theme::active().overlay)
        .border_1()
        .border_color(theme::active().border_strong)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::active().fg)
                .child("Commands"),
        )
        .when_some(root.modal_field.as_ref(), |el, field| {
            el.child(field.clone())
        })
        .child(
            div()
                .id("command-palette-results")
                .overflow_y_scroll()
                .track_scroll(&root.command_scroll)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .max_h(px(380.0))
                .when(!matching.is_empty(), |el| {
                    el.children(matching.iter().enumerate().map(|(index, command)| {
                        render_command_row(*command, index, index == selected, cx)
                    }))
                })
                .when(matching.is_empty(), |el| {
                    el.child(
                        div()
                            .py(px(10.0))
                            .text_xs()
                            .text_color(theme::active().muted)
                            .text_center()
                            .child("No matching commands"),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::active().muted)
                .child(format!(
                    "{} command{} · ↑↓ to navigate · ⏎ to run · Esc to close",
                    matching.len(),
                    if matching.len() == 1 { "" } else { "s" }
                )),
        )
        .into_any_element()
}

fn render_command_row(
    command: Command,
    index: usize,
    selected: bool,
    cx: &mut Context<NodusRoot>,
) -> AnyElement {
    let fg = if selected {
        theme::active().accent_fg
    } else {
        theme::active().fg
    };
    let bg = if selected {
        theme::active().accent
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
    };
    div()
        .id(("command-row", index))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.run_selected_command_at(command, window, cx);
        }))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .bg(bg)
        .text_color(fg)
        .text_sm()
        .flex()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .hover(|s| s.bg(theme::active().surface_hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon("terminal", 13.0, fg))
                .child(command.label()),
        )
        .into_any_element()
}

impl NodusRoot {
    /// Run the command currently highlighted by the palette.
    pub(super) fn run_selected_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let matching = matching_commands(&self.command_filter);
        let selected = clamped_selected(matching.len(), self.command_selected);
        let Some(command) = matching.get(selected).copied() else {
            return;
        };
        self.run_selected_command_at(command, window, cx);
    }

    fn run_selected_command_at(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if command.needs_workspace() && self.runtime.is_none() {
            self.dismiss_modal(window, cx);
            self.push_toast(ToastKind::Info, "Open a workspace first", cx);
            return;
        }

        self.dismiss_modal(window, cx);
        match command {
            Command::Resume => self.open_resume(&OpenResume, window, cx),
            Command::Settings => self.show_settings(window, cx),
            Command::Bookmarks => self.show_bookmarks(window, cx),
            Command::Backups => self.show_backups(window, cx),
            Command::Properties => {
                if let Some(note) = self.active_note().cloned() {
                    self.show_properties(note, window, cx);
                } else {
                    self.push_toast(ToastKind::Info, "Open a note first", cx);
                }
            }
            Command::NewNote => self.open_new_note_modal(&NewNote, window, cx),
            Command::NewFolder => self.open_new_folder_modal(&NewFolder, window, cx),
            Command::ReportProblem => {
                if let Err(error) = open::that(crate::diagnostics::report_url()) {
                    self.push_toast(
                        ToastKind::Error,
                        format!("Could not open bug report: {error}"),
                        cx,
                    );
                }
            }
            Command::Diagnostics => {
                let result = crate::diagnostics::directory().and_then(|path| {
                    std::fs::create_dir_all(&path)?;
                    open::that(path).map_err(anyhow::Error::from)
                });
                if let Err(error) = result {
                    self.push_toast(
                        ToastKind::Error,
                        format!("Could not open diagnostics: {error}"),
                        cx,
                    );
                }
            }
            Command::Recovery => self.show_recovery(window, cx),
            Command::DailyNotes => self.show_daily_notes(window, cx),
            Command::LinkDiscovery => {
                if let Some(note) = self.active_note().cloned() {
                    self.show_link_discovery(note, window, cx);
                } else {
                    self.push_toast(ToastKind::Info, "Open a note first", cx);
                }
            }
            Command::DailyNote => self.open_daily_note(&DailyNote, window, cx),
            Command::SearchWorkspace => self.open_search_panel(&FindInWorkspace, window, cx),
            Command::WorkspaceHealth => self.open_vault_health(&OpenVaultHealth, window, cx),
            Command::ProjectBoard => self.open_project_board(&OpenProjectBoard, window, cx),
            Command::QuickCapture => self.open_quick_capture(&QuickCapture, window, cx),
            Command::History => self.open_note_history(&OpenHistory, window, cx),
            Command::Template => self.open_template_picker(&OpenTemplatePicker, window, cx),
            Command::DeveloperWorkspace => {
                self.open_developer_workspace(&OpenDeveloperWorkspace, window, cx)
            }
            Command::CaptureCode => self.open_code_capture(&CaptureCodeRange, window, cx),
            Command::Save => self.save_active_note(&Save, window, cx),
            Command::Sync => self.sync_vault(&SyncVault, window, cx),
            Command::ToggleGraph => self.toggle_graph(&ToggleGraph, window, cx),
            Command::ToggleReading => self.toggle_reading(&ToggleReading, window, cx),
            Command::FindInNote => self.find_in_note_action(&FindInNote, window, cx),
            Command::ReplaceInNote => self.replace_in_note_action(&ReplaceInNote, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_filter_lists_every_command_in_order() {
        assert_eq!(matching_commands(""), Command::ALL);
    }

    #[test]
    fn filters_by_fuzzy_label_match() {
        assert_eq!(matching_commands("backup"), vec![Command::Backups]);
        assert_eq!(matching_commands("settings"), vec![Command::Settings]);
        assert!(matching_commands("zzzzz").is_empty());
    }

    #[test]
    fn selection_stays_inside_the_visible_commands() {
        assert_eq!(quick_switcher::next_selection(0, 3, true), 1);
        assert_eq!(quick_switcher::next_selection(2, 3, true), 2);
        assert_eq!(quick_switcher::next_selection(0, 3, false), 0);
        assert_eq!(quick_switcher::next_selection(1, 3, false), 0);
        assert_eq!(quick_switcher::next_selection(0, 0, true), 0);
    }

    #[test]
    fn out_of_range_selection_is_clamped_to_rendered_command() {
        assert_eq!(clamped_selected(3, usize::MAX), 2);
        assert_eq!(clamped_selected(0, usize::MAX), 0);
        assert_eq!(clamped_selected(3, 1), 1);
    }

    #[test]
    fn only_general_commands_work_without_a_workspace() {
        assert!(!Command::Settings.needs_workspace());
        assert!(!Command::Resume.needs_workspace());
        assert!(Command::NewNote.needs_workspace());
        assert!(Command::Save.needs_workspace());
    }
}
