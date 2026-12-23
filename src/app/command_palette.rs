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
    InsertTemplate,
    EditorMenu,
    InsertLink,
    ExtractSelection,
    AttachImage,
    ReopenClosedTab,
    Bold,
    Italic,
    InlineCode,
    InsertStructure,

    LoadMoreReading,
    Tags,
    Marketplace,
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
    Outline,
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
    ToggleGraphSound,
    ToggleReading,
    FindInNote,
    ReplaceInNote,
    OpenWorkspace,
    ToggleSidebar,
    ToggleFocusMode,
    ToggleBacklinks,
    ToggleLivePreview,
    CycleTheme,
    SplitVertical,
    SplitHorizontal,
    Unsplit,
    MoveTabToOtherPane,
    NextTab,
    PrevTab,
    GoBack,
    GoForward,
    CloseTab,
    CheckUpdates,
    ShowShortcuts,
}

impl Command {
    pub(super) const ALL: [Command; 59] = [
        Command::NewNote,
        Command::SearchWorkspace,
        Command::Outline,
        Command::DailyNote,
        Command::QuickCapture,
        Command::InsertTemplate,
        Command::EditorMenu,
        Command::InsertLink,
        Command::ExtractSelection,
        Command::AttachImage,
        Command::ReopenClosedTab,
        Command::Bold,
        Command::Italic,
        Command::InlineCode,
        Command::InsertStructure,
        Command::ToggleGraph,
        Command::Tags,
        Command::ToggleGraphSound,
        Command::ToggleReading,
        Command::LoadMoreReading,
        Command::ToggleLivePreview,
        Command::Resume,
        Command::Settings,
        Command::Marketplace,
        Command::Bookmarks,
        Command::Properties,
        Command::History,
        Command::LinkDiscovery,
        Command::WorkspaceHealth,
        Command::ProjectBoard,
        Command::DailyNotes,
        Command::Template,
        Command::Recovery,
        Command::Backups,
        Command::DeveloperWorkspace,
        Command::CaptureCode,
        Command::ReportProblem,
        Command::Diagnostics,
        Command::Save,
        Command::Sync,
        Command::FindInNote,
        Command::ReplaceInNote,
        Command::NewFolder,
        Command::OpenWorkspace,
        Command::ToggleSidebar,
        Command::ToggleFocusMode,
        Command::ToggleBacklinks,
        Command::CycleTheme,
        Command::SplitVertical,
        Command::SplitHorizontal,
        Command::Unsplit,
        Command::MoveTabToOtherPane,
        Command::NextTab,
        Command::PrevTab,
        Command::GoBack,
        Command::GoForward,
        Command::CloseTab,
        Command::CheckUpdates,
        Command::ShowShortcuts,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Command::InsertTemplate => "Insert template into note",
            Command::EditorMenu => "Open editor menu",

            Command::InsertLink => "Insert link",
            Command::ExtractSelection => "Extract selection into note",
            Command::AttachImage => "Attach image",
            Command::ReopenClosedTab => "Reopen closed tab",
            Command::Bold => "Bold selection",
            Command::Italic => "Italic selection",
            Command::InlineCode => "Inline code selection",
            Command::InsertStructure => "Insert Markdown structure",

            Command::Resume => "Resume my thinking",
            Command::Settings => "Settings",
            Command::Marketplace => "Plugin marketplace",
            Command::Bookmarks => "Bookmarks",
            Command::Backups => "Workspace backups",
            Command::Properties => "Edit note properties",
            Command::NewNote => "New note",
            Command::NewFolder => "New folder",
            Command::ReportProblem => "Report a problem",
            Command::Diagnostics => "Open diagnostics folder",
            Command::Recovery => "Recovery and trash",
            Command::DailyNotes => "Daily notes and tasks",
            Command::LinkDiscovery => "Backlinks and unlinked mentions",
            Command::DailyNote => "Open today's daily note",
            Command::SearchWorkspace => "Search workspace",
            Command::Tags => "Browse tags",
            Command::LoadMoreReading => "Load more reading content",
            Command::Outline => "Note heading outline",
            Command::WorkspaceHealth => "Check workspace health",
            Command::ProjectBoard => "Open project board",
            Command::QuickCapture => "Quick capture",
            Command::History => "Version history",
            Command::Template => "Create from template",
            Command::DeveloperWorkspace => "Open developer workspace",
            Command::CaptureCode => "Capture code range",
            Command::Save => "Save note",
            Command::Sync => "Sync Git workspace",
            Command::ToggleGraph => "Toggle graph view",
            Command::ToggleGraphSound => "Toggle graph sound",
            Command::ToggleReading => "Toggle reading mode",
            Command::FindInNote => "Find in note",
            Command::ReplaceInNote => "Find and replace in note",
            Command::OpenWorkspace => "Open workspace",
            Command::ToggleSidebar => "Toggle sidebar",
            Command::ToggleFocusMode => "Toggle focus mode",
            Command::ToggleBacklinks => "Toggle backlinks strip",
            Command::ToggleLivePreview => "Toggle live preview",
            Command::CycleTheme => "Cycle color theme",
            Command::SplitVertical => "Split editor vertically",
            Command::SplitHorizontal => "Split editor horizontally",
            Command::Unsplit => "Remove split",
            Command::MoveTabToOtherPane => "Move tab to other pane",
            Command::NextTab => "Next tab",
            Command::PrevTab => "Previous tab",
            Command::GoBack => "Go back",
            Command::GoForward => "Go forward",
            Command::CloseTab => "Close tab",
            Command::CheckUpdates => "Check for updates",
            Command::ShowShortcuts => "Keyboard shortcuts",
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Command::InsertTemplate => "file-text",
            Command::EditorMenu => "list",

            Command::InsertLink => "link",
            Command::ExtractSelection => "file-text",
            Command::AttachImage => "file-text",
            Command::ReopenClosedTab => "refresh",
            Command::Bold => "edit",
            Command::Italic => "edit",
            Command::InlineCode => "code",
            Command::InsertStructure => "plus",

            Command::Resume => "clock",
            Command::Settings => "settings",
            Command::Marketplace => "plugins",
            Command::Bookmarks => "bookmark",
            Command::Backups => "folder",
            Command::Properties => "edit",
            Command::NewNote => "plus",
            Command::NewFolder => "folder-plus",
            Command::ReportProblem => "alert-triangle",
            Command::Diagnostics => "info",
            Command::Recovery => "refresh",
            Command::DailyNotes => "calendar",
            Command::LinkDiscovery => "link",
            Command::DailyNote => "calendar",
            Command::SearchWorkspace => "search",
            Command::Tags => "tag",
            Command::LoadMoreReading => "chevron-down",
            Command::Outline => "list",
            Command::WorkspaceHealth => "check",
            Command::ProjectBoard => "list",
            Command::QuickCapture => "edit",
            Command::History => "clock",
            Command::Template => "file-text",
            Command::DeveloperWorkspace => "code",
            Command::CaptureCode => "code",
            Command::Save => "check",
            Command::Sync => "refresh",
            Command::ToggleGraph => "network",
            Command::ToggleGraphSound => "network",
            Command::ToggleReading => "book-open",
            Command::FindInNote => "search",
            Command::ReplaceInNote => "replace",
            Command::OpenWorkspace => "folder-open",
            Command::ToggleSidebar => "sidebar",
            Command::ToggleFocusMode => "book-open",
            Command::ToggleBacklinks => "link",
            Command::ToggleLivePreview => "edit",
            Command::CycleTheme => "palette",
            Command::SplitVertical => "split-vertical",
            Command::SplitHorizontal => "split-horizontal",
            Command::Unsplit => "x",
            Command::MoveTabToOtherPane => "arrow-right",
            Command::NextTab => "chevron-right",
            Command::PrevTab => "arrow-left",
            Command::GoBack => "arrow-left",
            Command::GoForward => "arrow-right",
            Command::CloseTab => "x",
            Command::CheckUpdates => "update",
            Command::ShowShortcuts => "help",
        }
    }

    /// Primary keyboard shortcut, shown as a trailing hint. `None` for
    /// commands that are only reachable from the palette (or menus).
    pub(super) fn shortcut(self) -> Option<&'static str> {
        Some(match self {
            Command::EditorMenu => "Shift+F10",
            Command::InsertLink => "Ctrl/Cmd+K",
            Command::ReopenClosedTab => "Ctrl/Cmd+Shift+T",
            Command::Bold => "Ctrl/Cmd+B",
            Command::Italic => "Ctrl/Cmd+I",
            Command::InlineCode => "Ctrl/Cmd+`",

            Command::OpenWorkspace => "Ctrl/Cmd+O",
            Command::Settings => "Ctrl/Cmd+,",
            Command::Bookmarks => "Ctrl/Cmd+Shift+M",
            Command::NewNote => "Ctrl/Cmd+N",
            Command::NewFolder => "Ctrl/Cmd+Shift+N",
            Command::QuickCapture => "Ctrl/Cmd+Shift+C",
            Command::DailyNote => "Ctrl/Cmd+D",
            Command::SearchWorkspace => "Ctrl/Cmd+Shift+F",
            Command::FindInNote => "Ctrl/Cmd+F",
            Command::ReplaceInNote => {
                if cfg!(target_os = "macos") {
                    "Cmd+Option+F"
                } else {
                    "Ctrl/Cmd+H"
                }
            }
            Command::Save => "Ctrl/Cmd+S",
            Command::ToggleReading => "Ctrl/Cmd+E / Esc",
            Command::ToggleLivePreview => "Ctrl/Cmd+Shift+E",
            Command::ToggleSidebar => "Ctrl/Cmd+Shift+B",
            Command::ToggleFocusMode => "Ctrl/Cmd+Shift+D",
            Command::ToggleBacklinks => "Ctrl/Cmd+Shift+L",
            Command::ToggleGraph => {
                if cfg!(target_os = "macos") {
                    "Cmd+Option+G"
                } else {
                    "Ctrl/Cmd+G"
                }
            }
            Command::CycleTheme => {
                if cfg!(target_os = "macos") {
                    "Cmd+Option+T"
                } else {
                    "Ctrl/Cmd+T"
                }
            }
            Command::SplitVertical => "Ctrl/Cmd+\\",
            Command::SplitHorizontal => "Ctrl/Cmd+-",
            Command::Unsplit => "Ctrl/Cmd+Shift+U",
            Command::NextTab => "Ctrl+Tab",
            Command::PrevTab => "Ctrl+Shift+Tab",
            Command::GoBack => {
                if cfg!(target_os = "macos") {
                    "Cmd+Option+←"
                } else {
                    "Alt+←"
                }
            }
            Command::GoForward => {
                if cfg!(target_os = "macos") {
                    "Cmd+Option+→"
                } else {
                    "Alt+→"
                }
            }
            Command::CloseTab => "Ctrl/Cmd+W",
            Command::ShowShortcuts => "F1",
            _ => return None,
        })
    }

    /// Extra search terms matched (fuzzy) in addition to the label, so
    /// "preferences", "kanban", or "inbox" find the right command.
    fn keywords(self) -> &'static str {
        match self {
            Command::InsertTemplate => "markdown snippet insert extension",
            Command::EditorMenu => "context format cut copy paste right click",

            Command::InsertLink => "url hyperlink markdown destination",
            Command::ExtractSelection => "split selected paragraph new linked note",
            Command::AttachImage => "paste screenshot picture attachment image",
            Command::ReopenClosedTab => "restore recently closed note",
            Command::Bold => "format strong markdown",
            Command::Italic => "format emphasis markdown",
            Command::InlineCode => "format monospace markdown",
            Command::InsertStructure => "slash heading table callout code checklist template",

            Command::Resume => "session decisions context thinking",
            Command::Settings => "preferences options appearance font",
            Command::Marketplace => "extensions install enable manage plugins",
            Command::Bookmarks => "saved searches shortcuts",
            Command::Backups => "snapshot archive verify restore copy",
            Command::Properties => "frontmatter metadata yaml fields",
            Command::NewNote => "create note file page",
            Command::NewFolder => "create directory folder",
            Command::ReportProblem => "bug issue feedback support",
            Command::Diagnostics => "logs debug folder local data",
            Command::Recovery => "trash drafts deleted restore recover",
            Command::DailyNotes => "calendar journal tasks settings",
            Command::LinkDiscovery => "mentions unlinked incoming links",
            Command::DailyNote => "today journal calendar",
            Command::SearchWorkspace => "find grep text contents",
            Command::Tags => "labels hashtags browse filter",
            Command::LoadMoreReading => "preview chunk lines continue",
            Command::Outline => "headings sections navigate toc copy link",
            Command::WorkspaceHealth => "orphans unresolved missing attachments check",
            Command::ProjectBoard => "kanban status board frontmatter cards",
            Command::QuickCapture => "inbox jot capture note quickly",
            Command::History => "versions snapshots restore previous undo",
            Command::Template => "starter scaffold new note from",
            Command::DeveloperWorkspace => "git branch changed files code repository",
            Command::CaptureCode => "code range lines source snippet",
            Command::Save => "write disk persist",
            Command::Sync => "git push pull remote",
            Command::ToggleGraph => "network nodes links view",
            Command::ToggleGraphSound => "audio mute sound chime trace pluck",
            Command::ToggleReading => "preview read mode source",
            Command::FindInNote => "search text locate",
            Command::ReplaceInNote => "search replace text substitute",
            Command::OpenWorkspace => "folder existing switch browse",
            Command::ToggleSidebar => "files panel hide show rail",
            Command::ToggleFocusMode => "zen distraction free writing hide chrome",
            Command::ToggleBacklinks => "references links incoming panel hide show",
            Command::ToggleLivePreview => "inline markdown edit preview",
            Command::CycleTheme => "color appearance dark light palette",
            Command::SplitVertical => "pane side by side columns editor",
            Command::SplitHorizontal => "pane stacked rows editor",
            Command::Unsplit => "pane close split single",
            Command::MoveTabToOtherPane => "move send tab pane split transfer",
            Command::NextTab => "advance switch open tab",
            Command::PrevTab => "switch open tab previous",
            Command::GoBack => "history previous note back",
            Command::GoForward => "history next note forward",
            Command::CloseTab => "close active tab",
            Command::CheckUpdates => "version download upgrade release",
            Command::ShowShortcuts => "keys keyboard help bindings",
        }
    }

    /// Commands that require an open workspace.
    fn needs_workspace(self) -> bool {
        !matches!(
            self,
            Command::Settings
                | Command::Marketplace
                | Command::ReportProblem
                | Command::Diagnostics
                | Command::Resume
                | Command::Backups
                | Command::Bookmarks
                | Command::OpenWorkspace
                | Command::ToggleSidebar
                | Command::ToggleFocusMode
                | Command::CycleTheme
                | Command::CheckUpdates
                | Command::ShowShortcuts
        )
    }
}

/// Filter the command list with the same fuzzy matching used by Quick
/// Switcher, falling back to each command's keyword list.
pub(super) fn matching_commands(filter: &str) -> Vec<Command> {
    Command::ALL
        .iter()
        .copied()
        .filter(|command| {
            // Keywords match per word: a single keyword like "kanban" or
            // "inbox" should hit, but a subsequence scattered across
            // several words ("backup" in "bug issue feedback support")
            // must not produce false positives.
            quick_switcher::fuzzy_match(filter, command.label())
                || command
                    .keywords()
                    .split_whitespace()
                    .any(|word| quick_switcher::fuzzy_match(filter, word))
                || (filter.contains(' ') && quick_switcher::fuzzy_match(filter, command.keywords()))
        })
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
                "pageup" => this.command_selected = this.command_selected.saturating_sub(8),
                "pagedown" => {
                    this.command_selected = this
                        .command_selected
                        .saturating_add(8)
                        .min(count.saturating_sub(1))
                }
                _ => return,
            }
            this.command_scroll.scroll_to_item(this.command_selected);
            cx.stop_propagation();
            cx.notify();
        }))
        .w(px(theme::PICKER_WIDTH))
        .p(px(theme::PANEL_PADDING))
        .rounded(px(theme::PANEL_RADIUS))
        .bg(theme::active().overlay)
        .border_1()
        .border_color(theme::active().border_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_2))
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
    let theme = theme::active();
    let fg = theme.fg;
    let bg = if selected {
        theme.accent_soft
    } else {
        theme::hsla(0.0, 0.0, 0.0, 0.0)
    };
    div()
        .id(("command-row", index))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.command_selected != index {
                this.command_selected = index;
                cx.notify();
            }
        }))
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
        .cursor_pointer()
        .hover(|s| {
            s.bg(if selected {
                theme.accent_soft
            } else {
                theme.surface_hover
            })
        })
        .child(icon(
            command.icon(),
            14.0,
            if selected { theme.accent } else { theme.muted },
        ))
        .child(div().flex_1().min_w_0().child(command.label()))
        .when_some(command.shortcut(), |el, shortcut| {
            el.child(crate::app::components::shortcut_hint(shortcut, theme))
        })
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
            Command::InsertTemplate => self.insert_template_action(&InsertTemplate, window, cx),
            Command::EditorMenu => {
                self.dispatch_writing_action(Box::new(EditorContextMenu), window, cx)
            }
            Command::InsertLink => self.insert_link_action(&InsertLink, window, cx),
            Command::ExtractSelection => {
                self.extract_selection_action(&ExtractSelection, window, cx)
            }
            Command::AttachImage => self.attach_image_action(&AttachImage, window, cx),
            Command::ReopenClosedTab => self.reopen_closed_tab(&ReopenClosedTab, window, cx),
            Command::Bold => self.dispatch_writing_action(Box::new(EditorToggleBold), window, cx),
            Command::Italic => {
                self.dispatch_writing_action(Box::new(EditorToggleItalic), window, cx)
            }
            Command::InlineCode => {
                self.dispatch_writing_action(Box::new(EditorToggleCode), window, cx)
            }
            Command::InsertStructure => {
                self.dispatch_writing_action(Box::new(EditorOpenWritingMenu), window, cx)
            }

            Command::Resume => self.open_resume(&OpenResume, window, cx),
            Command::Settings => self.show_settings(window, cx),
            Command::Marketplace => self.toggle_market(window, cx),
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
            Command::LoadMoreReading => {
                let note = self
                    .active_tab_item()
                    .and_then(|tab| tab.note())
                    .filter(|tab| tab.reading)
                    .map(|tab| tab.note.clone());
                if let Some(note) = note {
                    self.load_more_reading(note, cx);
                } else {
                    self.push_toast(
                        ToastKind::Info,
                        "Open a note in Reading mode to load more content",
                        cx,
                    );
                }
            }
            Command::Tags => self.show_tags(window, cx),
            Command::Outline => self.show_outline(window, cx),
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
            Command::ToggleGraphSound => self.set_graph_sound(!self.graph_sound_enabled, cx),
            Command::ToggleReading => self.toggle_reading(&ToggleReading, window, cx),
            Command::FindInNote => self.find_in_note_action(&FindInNote, window, cx),
            Command::ReplaceInNote => self.replace_in_note_action(&ReplaceInNote, window, cx),
            Command::OpenWorkspace => self.open_workspace_action(&OpenWorkspace, window, cx),
            Command::ToggleSidebar => self.toggle_sidebar(&ToggleSidebar, window, cx),
            Command::ToggleFocusMode => self.toggle_focus_mode(&ToggleFocusMode, window, cx),
            Command::ToggleBacklinks => self.toggle_backlinks(&ToggleBacklinks, window, cx),
            Command::ToggleLivePreview => self.toggle_live_preview(&ToggleLivePreview, window, cx),
            Command::CycleTheme => self.set_theme(&SetTheme, window, cx),
            Command::SplitVertical => self.split_vertical_action(&SplitVertical, window, cx),
            Command::SplitHorizontal => self.split_horizontal_action(&SplitHorizontal, window, cx),
            Command::Unsplit => self.unsplit_action(&Unsplit, window, cx),
            Command::MoveTabToOtherPane => {
                self.move_tab_to_other_pane_action(&MoveTabToOtherPane, window, cx)
            }
            Command::NextTab => self.next_tab(&NextTab, window, cx),
            Command::PrevTab => self.prev_tab(&PrevTab, window, cx),
            Command::GoBack => self.navigate_back(&NavigateBack, window, cx),
            Command::GoForward => self.navigate_forward(&NavigateForward, window, cx),
            Command::CloseTab => self.close_active_tab(&CloseTab, window, cx),
            Command::CheckUpdates => self.check_for_updates(cx, true),
            Command::ShowShortcuts => self.show_shortcuts(&ShowShortcuts, window, cx),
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
        // "settings" also matches DailyNotes via its keyword list; the
        // Settings command itself must rank first.
        let settings = matching_commands("settings");
        assert_eq!(settings.first(), Some(&Command::Settings));
        assert!(matching_commands("zzzzz").is_empty());
    }

    #[test]
    fn filters_by_keywords() {
        assert!(matching_commands("load more").contains(&Command::LoadMoreReading));
        assert!(matching_commands("kanban").contains(&Command::ProjectBoard));
        assert_eq!(
            matching_commands("focus mode"),
            vec![Command::ToggleFocusMode]
        );
        assert!(matching_commands("backlinks").contains(&Command::ToggleBacklinks));
        assert!(matching_commands("inbox").contains(&Command::QuickCapture));
        assert!(matching_commands("preferences").contains(&Command::Settings));
        assert!(matching_commands("orphans").contains(&Command::WorkspaceHealth));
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
        assert!(!Command::OpenWorkspace.needs_workspace());
        assert!(!Command::ToggleSidebar.needs_workspace());
        assert!(!Command::CycleTheme.needs_workspace());
        assert!(!Command::CheckUpdates.needs_workspace());
        assert!(Command::NewNote.needs_workspace());
        assert!(Command::Save.needs_workspace());
        assert!(Command::NextTab.needs_workspace());
        assert!(Command::SplitVertical.needs_workspace());
    }
}
