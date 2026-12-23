use super::*;
use gpui::{ClipboardItem, KeyDownEvent, Pixels, Point, anchored, deferred};

#[derive(Clone)]
pub(super) enum MenuTarget {
    Entry { path: PathBuf, kind: FileKind },
    Editor { note: NoteId },
    App,
    Tools,
}

#[derive(Clone)]
pub(super) struct PopupMenu {
    target: MenuTarget,
    position: Point<Pixels>,
    selected: usize,
}

impl PopupMenu {
    pub(super) fn editor(note: NoteId, position: Point<Pixels>) -> Self {
        Self {
            target: MenuTarget::Editor { note },
            position,
            selected: 0,
        }
    }
}

#[derive(Clone, Copy)]
enum MenuAction {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Bold,
    Italic,
    InlineCode,
    InsertLink,
    ExtractSelection,
    AttachImage,
    Tags,
    Graph,
    Bookmarks,
    Plugins,
    NewNote,
    NewFolder,
    Rename,
    Move,
    CopyPath,
    Reveal,
    Delete,
    Update,
    Theme,
    Commands,
    Help,
}

impl MenuTarget {
    fn actions(&self) -> Vec<(MenuAction, &'static str, &'static str)> {
        match self {
            Self::Editor { .. } => vec![
                (MenuAction::Undo, "refresh", "Undo"),
                (MenuAction::Redo, "refresh", "Redo"),
                (MenuAction::Cut, "edit", "Cut"),
                (MenuAction::Copy, "copy", "Copy"),
                (MenuAction::Paste, "clipboard-copy", "Paste"),
                (MenuAction::Bold, "edit", "Bold"),
                (MenuAction::Italic, "edit", "Italic"),
                (MenuAction::InlineCode, "code", "Inline code"),
                (MenuAction::InsertLink, "link", "Insert link…"),
                (
                    MenuAction::ExtractSelection,
                    "file-text",
                    "Extract into note…",
                ),
                (MenuAction::AttachImage, "file-text", "Attach image…"),
            ],
            Self::Entry { kind, .. } => {
                let mut actions = Vec::new();
                if *kind == FileKind::Folder {
                    actions.push((MenuAction::NewNote, "plus", "New note"));
                    actions.push((MenuAction::NewFolder, "folder-plus", "New folder"));
                }
                actions.extend([
                    (MenuAction::Rename, "edit", "Rename..."),
                    (MenuAction::Move, "folder", "Move to..."),
                    (MenuAction::CopyPath, "copy", "Copy path"),
                    (
                        MenuAction::Reveal,
                        "external-link",
                        "Show in system file manager",
                    ),
                    (MenuAction::Delete, "trash", "Delete..."),
                ]);
                actions
            }
            Self::Tools => vec![
                (MenuAction::Tags, "tag", "Browse tags"),
                (MenuAction::Graph, "network", "Graph"),
                (MenuAction::Bookmarks, "bookmark", "Bookmarks"),
                (MenuAction::Plugins, "plugins", "Plugins"),
            ],
            Self::App => vec![
                (MenuAction::Commands, "list", "Command palette"),
                (MenuAction::Theme, "palette", "Change theme"),
                (MenuAction::Update, "update", "Check for updates"),
                (MenuAction::Help, "help", "Keyboard shortcuts"),
            ],
        }
    }
}

impl NodusRoot {
    pub(super) fn show_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.graph_open = false;
        self.plugins.leave_market();
        self.set_sidebar_mode(SidebarMode::Tags, window, cx);
        self.save_session_state(cx);
    }

    pub(super) fn select_document_view(
        &mut self,
        view: EditorMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.active_tab_item_mut().and_then(TabItem::note_mut) else {
            return;
        };
        let entering_reading = !note.reading && view == EditorMode::Reading;
        let leaving_reading = note.reading && view != EditorMode::Reading;
        if let Some(editor) = note.editor.clone() {
            if entering_reading {
                let editor = editor.read(cx);
                let block = editor.reading_block_for_offset(editor.cursor());
                note.reading_scroll.scroll_to_top_of_item(block);
            } else if leaving_reading {
                let top = note.reading_scroll.top_item();
                editor.update(cx, |editor, cx| {
                    let current = editor.reading_block_for_offset(editor.cursor());
                    if current != top {
                        let offset = editor
                            .reading_document()
                            .source_offsets
                            .get(top)
                            .copied()
                            .unwrap_or(0);
                        editor.reveal_source_offset(offset, cx);
                    }
                });
            }
        }
        note.reading = view == EditorMode::Reading;
        if view != EditorMode::Reading {
            self.apply_live_preview(view == EditorMode::LivePreview, cx);
        }
        self.focus_active_editor(window, cx);
        self.save_session_state(cx);
        cx.notify();
    }

    pub(super) fn open_popup_menu(
        &mut self,
        target: MenuTarget,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_some() {
            return;
        }
        if let MenuTarget::Entry { path, .. } = &target {
            self.selected_entry = Some(path.clone());
        }
        self.drag_source = None;
        self.drag_target = None;
        self.popup_menu = Some(PopupMenu {
            target,
            position,
            selected: 0,
        });
        window.focus(&self.popup_focus);
        cx.notify();
    }

    fn popup_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.popup_menu.as_mut() else {
            return;
        };
        let count = menu.target.actions().len();
        match event.keystroke.key.as_str() {
            "up" => menu.selected = (menu.selected + count - 1) % count,
            "down" => menu.selected = (menu.selected + 1) % count,
            "home" => menu.selected = 0,
            "end" => menu.selected = count - 1,
            "enter" => {
                let action = menu.target.actions()[menu.selected].0;
                self.run_popup_action(action, window, cx);
            }
            "escape" | "tab" => {
                self.popup_menu = None;
                self.focus_active_editor(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    pub(super) fn update_label(&self) -> String {
        match &self.update_download {
            UpdateDownload::Downloading(percent) => format!("Downloading update {percent}%"),
            UpdateDownload::Ready(_) => "Restart to update".into(),
            UpdateDownload::Installing => "Preparing restart...".into(),
            UpdateDownload::Idle if self.checking_update => "Checking for updates...".into(),
            UpdateDownload::Idle if self.update_available.is_some() => "Download update".into(),
            UpdateDownload::Idle => "Check for updates".into(),
        }
    }

    pub(super) fn render_popup_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.popup_menu.clone().expect("visible popup");
        let items = menu.target.actions();
        let theme = self.theme;
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(6.0))
                .child(
                    div()
                        .id("popup-menu")
                        .track_focus(&self.popup_focus)
                        .on_key_down(cx.listener(Self::popup_key))
                        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                            this.popup_menu = None;
                            this.focus_active_editor(window, cx);
                            cx.notify();
                        }))
                        .occlude()
                        .w(px(242.0))
                        .p(px(5.0))
                        .rounded(px(crate::app::theme::PANEL_RADIUS))
                        .bg(theme.overlay)
                        .border_1()
                        .border_color(theme.border_strong)
                        .focus(|style| style.border_color(theme.focus))
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .children(items.into_iter().enumerate().map(
                            |(index, (action, glyph, label))| {
                                let destructive = matches!(action, MenuAction::Delete);
                                let label = if matches!(action, MenuAction::Update) {
                                    self.update_label()
                                } else {
                                    label.into()
                                };
                                div()
                                    .id(("popup-action", index))
                                    .h(px(crate::app::theme::CONTROL_HEIGHT))
                                    .px(px(8.0))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(9.0))
                                    .text_sm()
                                    .text_color(if destructive { theme.danger } else { theme.fg })
                                    .when(index == menu.selected, |el| {
                                        el.bg(theme.surface_hover)
                                            .font_weight(super::typography::MEDIUM)
                                    })
                                    .cursor_pointer()
                                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                        if let Some(menu) = &mut this.popup_menu
                                            && menu.selected != index
                                        {
                                            menu.selected = index;
                                            cx.notify();
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.run_popup_action(action, window, cx)
                                    }))
                                    .child(icon(
                                        glyph,
                                        15.0,
                                        if destructive {
                                            theme.danger
                                        } else {
                                            theme.muted
                                        },
                                    ))
                                    .child(div().flex_1().min_w_0().child(label))
                                    .when_some(
                                        match action {
                                            MenuAction::Undo => Some("Ctrl/Cmd+Z"),
                                            MenuAction::Redo => Some("Ctrl/Cmd+Shift+Z"),
                                            MenuAction::Cut => Some("Ctrl/Cmd+X"),
                                            MenuAction::Copy => Some("Ctrl/Cmd+C"),
                                            MenuAction::Paste => Some("Ctrl/Cmd+V"),
                                            MenuAction::Bold => Some("Ctrl/Cmd+B"),
                                            MenuAction::Italic => Some("Ctrl/Cmd+I"),
                                            MenuAction::InlineCode => Some("Ctrl/Cmd+`"),
                                            MenuAction::InsertLink => Some("Ctrl/Cmd+K"),
                                            MenuAction::Commands => Some("Ctrl/Cmd+Shift+P"),
                                            MenuAction::Theme => {
                                                Some(if cfg!(target_os = "macos") {
                                                    "Cmd+Option+T"
                                                } else {
                                                    "Ctrl/Cmd+T"
                                                })
                                            }
                                            MenuAction::Graph => {
                                                Some(if cfg!(target_os = "macos") {
                                                    "Cmd+Option+G"
                                                } else {
                                                    "Ctrl+G"
                                                })
                                            }
                                            MenuAction::Bookmarks => {
                                                Some(if cfg!(target_os = "macos") {
                                                    "Cmd+Shift+M"
                                                } else {
                                                    "Ctrl+Shift+M"
                                                })
                                            }
                                            MenuAction::Rename => Some("F2"),
                                            MenuAction::Help => Some("F1"),
                                            _ => None,
                                        },
                                        |el, shortcut| {
                                            el.child(crate::app::components::shortcut_hint(
                                                shortcut, theme,
                                            ))
                                        },
                                    )
                            },
                        )),
                ),
        )
        .with_priority(2)
    }

    fn run_popup_action(
        &mut self,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.popup_menu.take() else {
            return;
        };
        if self.modal.is_some() || self.scanning {
            return;
        }
        if let MenuTarget::Editor { note } = &menu.target {
            if !self.editor_can_write(note) {
                return;
            }
            self.pane_tabs.focus_key(&TabKey::Note(note.clone()));
        }
        self.focus_active_editor(window, cx);
        if let MenuTarget::Entry { path, .. } = menu.target {
            if !self
                .runtime
                .as_ref()
                .is_some_and(|rt| rt.workspace.tree().find(&path).is_some())
            {
                self.push_toast(ToastKind::Info, "This entry is no longer available", cx);
                return;
            }
            self.selected_entry = Some(path);
        }
        match action {
            MenuAction::Undo => window.dispatch_action(Box::new(EditorUndo), cx),
            MenuAction::Redo => window.dispatch_action(Box::new(EditorRedo), cx),
            MenuAction::Cut => window.dispatch_action(Box::new(EditorCut), cx),
            MenuAction::Copy => window.dispatch_action(Box::new(EditorCopy), cx),
            MenuAction::Paste => window.dispatch_action(Box::new(EditorPaste), cx),
            MenuAction::Bold => window.dispatch_action(Box::new(EditorToggleBold), cx),
            MenuAction::Italic => window.dispatch_action(Box::new(EditorToggleItalic), cx),
            MenuAction::InlineCode => window.dispatch_action(Box::new(EditorToggleCode), cx),
            MenuAction::InsertLink => self.insert_link_action(&InsertLink, window, cx),
            MenuAction::ExtractSelection => {
                self.extract_selection_action(&ExtractSelection, window, cx)
            }
            MenuAction::AttachImage => self.attach_image_action(&AttachImage, window, cx),
            MenuAction::Tags => self.show_tags(window, cx),
            MenuAction::Graph => self.toggle_graph(&ToggleGraph, window, cx),
            MenuAction::Bookmarks => self.show_bookmarks(window, cx),
            MenuAction::Plugins => self.toggle_market(window, cx),
            MenuAction::NewNote => self.open_new_note_modal(&NewNote, window, cx),
            MenuAction::NewFolder => self.open_new_folder_modal(&NewFolder, window, cx),
            MenuAction::Rename => self.open_rename_selected_modal(&RenameSelected, window, cx),
            MenuAction::Move => self.prompt_move_selected(window, cx),
            MenuAction::CopyPath => {
                if let (Some(runtime), Some(relative)) = (&self.runtime, &self.selected_entry) {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        runtime
                            .workspace
                            .root()
                            .join(relative)
                            .display()
                            .to_string(),
                    ));
                }
            }
            MenuAction::Reveal => self.reveal_selected(cx),
            MenuAction::Delete => self.open_delete_selected_modal(&DeleteSelected, window, cx),
            MenuAction::Update => self.open_update(cx),
            MenuAction::Theme => self.set_theme(&SetTheme, window, cx),
            MenuAction::Commands => self.show_command_palette(&CommandPalette, window, cx),
            MenuAction::Help => self.show_shortcuts(&ShowShortcuts, window, cx),
        }
        cx.notify();
    }

    fn prompt_move_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(runtime), Some(source)) = (&self.runtime, self.selected_entry.clone()) else {
            return;
        };
        let root = runtime.workspace.root().to_path_buf();
        let request = self.load_request;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a destination folder inside this workspace".into()),
        });
        let handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = handle.update(cx, |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if this.load_request != request {
                            return;
                        }
                        let Ok(target) = folder.strip_prefix(&root) else {
                            this.push_toast(
                                ToastKind::Error,
                                "Choose a folder inside the current workspace",
                                cx,
                            );
                            return;
                        };
                        this.pending_drag_source = Some(source);
                        this.pending_drag_target = Some(target.to_path_buf());
                        this.modal = Some(ModalKind::ConfirmDragMove);
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }
}
