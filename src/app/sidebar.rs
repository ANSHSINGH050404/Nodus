//! Workspace navigation, file explorer, search, tags, and entry actions.

use std::path::PathBuf;

use gpui::{Context, MouseButton, SharedString, Window, div, prelude::*, px, uniform_list};

use crate::app::{
    NodusRoot,
    actions::{NewFolder, NewNote, RefreshWorkspace},
    assets::icon,
    components::{
        badge, empty_state, icon_button_with_optional_tooltip, icon_button_with_rotating_tooltip,
        icon_button_with_tooltip, secondary_button,
    },
    menus::MenuTarget,
    state::{
        ModalKind, SidebarMode, TreeRow, TreeRowInteraction, filter_tree, finish_tree_interaction,
    },
    theme::{self, Theme, hsla},
};
use crate::workspace::FileKind;

impl NodusRoot {
    pub(super) fn close_file_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_filter_open && self.file_filter.is_empty() {
            return;
        }
        self.file_filter_open = false;
        self.file_filter.clear();
        self.file_filter_field
            .update(cx, |field, cx| field.set_text("", false, cx));
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn toggle_file_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_filter_open || !self.file_filter.is_empty() {
            self.close_file_filter(window, cx);
        } else {
            self.file_filter_open = true;
            self.file_filter_field.read(cx).focus(window);
            cx.notify();
        }
    }
}

// Preserve the docked preference while the sidebar is a temporary overlay.
pub(super) fn needs_overlay(width: f32, viewport: f32) -> bool {
    viewport - width - theme::PANEL_GAP < theme::MIN_CONTENT_WIDTH
}

impl NodusRoot {
    pub(super) fn sidebar_visible(&self) -> bool {
        self.sidebar_overlay.unwrap_or(self.sidebar_open)
    }

    pub(super) fn hide_sidebar_overlay(&mut self) {
        if let Some(open) = &mut self.sidebar_overlay {
            *open = false;
        }
        self.focus_sidebar_open = false;
    }
}

pub fn render_sidebar(
    root: &mut NodusRoot,
    window: &mut Window,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let t = root.theme;
    // Focus mode summons the sidebar as a temporary overlay even though the
    // docked overlay decision is suspended while it is active.
    let overlay = root.sidebar_overlay.is_some() || (root.focus_mode && root.focus_sidebar_open);
    let width = root
        .sidebar_width
        .min((f32::from(window.viewport_size().width) - 32.0).max(1.0));
    let has_workspace = root.runtime.is_some();
    let mode = root.sidebar_mode;
    let mode_button = |id, target, glyph, label, cx: &mut Context<NodusRoot>| {
        nav_button(
            id,
            glyph,
            label,
            mode == target && !root.graph_open && !root.plugins.market,
            t,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            if this.graph_open {
                this.graph_open = false;
                this.save_session_state(cx);
                this.focus_active_editor(window, cx);
            }
            this.plugins.leave_market();
            this.set_sidebar_mode(target, window, cx);
        }))
    };
    let nav = div()
        .flex()
        .gap(px(theme::SPACE_1))
        .child(mode_button("nav-files", SidebarMode::Files, "folder", "Files", cx).flex_1())
        .child(mode_button("nav-search", SidebarMode::Search, "search", "Search", cx).flex_1());
    let tools_label = if root.graph_open {
        "Tools · Graph"
    } else if root.plugins.market {
        "Tools · Plugins"
    } else if mode == SidebarMode::Tags {
        "Tools · Tags"
    } else {
        "Tools"
    };
    let footer = div()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_1))
        .when(has_workspace, |el| {
            el.child(
                nav_button(
                    "nav-tools",
                    "list",
                    tools_label,
                    root.graph_open || root.plugins.market || mode == SidebarMode::Tags,
                    t,
                )
                .child(div().flex_1())
                .child(icon("chevron-down", 14.0, t.muted))
                .on_click(cx.listener(
                    |this, event: &gpui::ClickEvent, window, cx| {
                        this.open_popup_menu(MenuTarget::Tools, event.position(), window, cx);
                    },
                )),
            )
        })
        .child(
            nav_button("nav-settings", "settings", "Settings", false, t)
                .on_click(cx.listener(|this, _, window, cx| this.show_settings(window, cx))),
        );
    div()
        .flex()
        .h_full()
        .flex_shrink_0()
        .child(
            div()
                .id("workspace-sidebar")
                .w(px(width))
                .h_full()
                .bg(t.shell)
                .py(px(6.0))
                .px(px(8.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .when(overlay, |el| {
                    el.occlude()
                        .rounded(px(theme::PANEL_RADIUS))
                        .shadow_lg()
                        .border_1()
                        .border_color(t.border)
                })
                .when(has_workspace, |el| {
                    el.child(
                        nav_button(
                            "sidebar-workspace",
                            "workspace",
                            root.runtime.as_ref().unwrap().workspace.name(),
                            false,
                            t,
                        )
                        .h(px(theme::HEADER_HEIGHT))
                        .child(div().flex_1())
                        .child(icon("chevron-down", 12.0, t.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::WorkspaceSwitcher);
                            this.modal_field = None;
                            cx.notify();
                        })),
                    )
                    .child(
                        nav_button("sidebar-quick-search", "search", "Search notes", false, t)
                            .bg(t.surface)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_quick_switcher(
                                    &crate::app::actions::QuickSwitcher,
                                    window,
                                    cx,
                                )
                            })),
                    )
                    .child(nav)
                    .child(
                        nav_button("sidebar-new-note", "plus", "New note", true, t).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.open_new_note_modal(&NewNote, window, cx)
                            }),
                        ),
                    )
                    .child(render_sidebar_header(
                        root,
                        mode,
                        has_workspace,
                        cx,
                    ))
                })
                .child(render_sidebar_body(root, mode, cx))
                .child(footer),
        )
        .when(!overlay, |el| {
            el.child(
                div()
                    .id("sidebar-resizer")
                    .w(px(theme::PANEL_GAP))
                    .h_full()
                    .cursor_col_resize()
                    .hover(|s| s.bg(t.accent_dim))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.resizing_sidebar = true;
                            cx.notify();
                        }),
                    ),
            )
        })
}

fn nav_button(
    id: &'static str,
    glyph: &'static str,
    label: &str,
    selected: bool,
    t: Theme,
) -> gpui::Stateful<gpui::Div> {
    let color = if selected { t.fg } else { t.dim };
    div()
        .id(id)
        .min_w_0()
        .tab_index(0)
        .key_context("NodusControl")
        .h(px(theme::ROW_HEIGHT))
        .flex_shrink_0()
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(theme::CONTROL_RADIUS))
        .border_1()
        .border_color(hsla(0., 0., 0., 0.))
        .focus(|s| s.border_color(t.focus))
        .when(selected, |el| el.bg(t.row_active))
        .hover(|s| s.bg(t.surface_hover).text_color(t.fg))
        .text_sm()
        .when(selected, |el| el.font_weight(super::typography::MEDIUM))
        .text_color(color)
        .cursor_pointer()
        .child(icon(glyph, 16.0, color))
        .child(div().min_w_0().truncate().child(label.to_owned()))
}

fn render_sidebar_header(
    root: &NodusRoot,
    mode: SidebarMode,
    has_workspace: bool,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let heading = match mode {
        SidebarMode::Files => "Folders",
        SidebarMode::Search => "Workspace search",
        SidebarMode::Tags => "All tags",
    };
    let refresh_angle = root.refresh_spin_angle();

    div()
        .h(px(30.0))
        .flex_shrink_0()
        .pl(px(8.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(root.theme.dim)
                .child(heading),
        )
        .child(div().flex().items_center().gap(px(2.0)).when(
            has_workspace && mode == SidebarMode::Files,
            |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            icon_button_with_tooltip(
                                "btn-new-note",
                                "plus",
                                "New note",
                                false,
                                root.theme,
                            )
                            .size(px(26.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.open_new_note_modal(&NewNote, window, cx);
                                },
                            )),
                        )
                        .child(
                            icon_button_with_tooltip(
                                "btn-new-folder",
                                "folder-plus",
                                "New folder",
                                false,
                                root.theme,
                            )
                            .size(px(26.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.open_new_folder_modal(&NewFolder, window, cx);
                                },
                            )),
                        )
                        .child(
                            icon_button_with_tooltip(
                                "btn-filter-files",
                                "search",
                                "Filter files",
                                root.file_filter_open || !root.file_filter.is_empty(),
                                root.theme,
                            )
                            .size(px(26.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| this.toggle_file_filter(window, cx),
                            )),
                        )
                        .child(
                            icon_button_with_rotating_tooltip(
                                "btn-refresh-ws",
                                "refresh",
                                if refresh_angle.is_some() {
                                    "Refreshing workspace…"
                                } else {
                                    "Refresh workspace"
                                },
                                false,
                                refresh_angle,
                                root.theme,
                            )
                            .size(px(26.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.refresh_workspace(&RefreshWorkspace, window, cx);
                                },
                            )),
                        ),
                )
            },
        ))
}

fn render_sidebar_body(
    root: &mut NodusRoot,
    mode: SidebarMode,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    if root.scanning {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(root.theme.muted)
            .child("Scanning workspace...")
            .into_any_element();
    }

    if root.runtime.is_none() {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(empty_state(
                "folder",
                "No workspace open",
                "Open an existing folder of Markdown notes or create a new one.",
                vec![
                    secondary_button("sidebar-open-folder", "Open Folder", root.theme)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.prompt_open_workspace(window, cx);
                        }))
                        .into_any_element(),
                ],
                root.theme,
            ))
            .into_any_element();
    }

    match mode {
        SidebarMode::Files => render_file_explorer(root, cx).into_any_element(),
        SidebarMode::Search => render_search(root, cx).into_any_element(),
        SidebarMode::Tags => render_tags(root, cx).into_any_element(),
    }
}

fn render_search(root: &mut NodusRoot, cx: &mut Context<NodusRoot>) -> impl IntoElement {
    let query = root.sidebar_search_query.clone();
    let hits = root.sidebar_search_results.clone();
    let request_id = root.sidebar_search_request;
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .p(px(10.0))
        .gap(px(8.0))
        .child(root.sidebar_search_field.clone().into_any_element())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_xs().text_color(root.theme.muted).child(
                    if query.trim().is_empty() {
                        "Titles and note contents".to_string()
                    } else {
                        format!("{} results · Enter opens first", hits.len())
                    },
                ))
                .when(!query.trim().is_empty(), |el| {
                    el.child(
                        icon_button_with_tooltip(
                            "sidebar-search-clear",
                            "x",
                            "Clear search",
                            false,
                            root.theme,
                        )
                        .size(px(24.0))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sidebar_search_field.update(cx, |field, cx| {
                                field.set_text("", false, cx);
                                cx.emit(crate::app::text_field::TextFieldEvent::Changed(
                                    String::new(),
                                ));
                            });
                            this.sidebar_search_field.read(cx).focus(window);
                        })),
                    )
                }),
        )
        .child(
            div()
                .id("sidebar-search-results")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(hits.into_iter().enumerate().map(|(idx, hit)| {
                    div()
                        .id(("search-hit", idx))
                        .px(px(8.0))
                        .py(px(7.0))
                        .rounded(px(5.0))
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(root.theme.surface_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_sidebar_search_result(idx, request_id, window, cx)
                        }))
                        .child(div().text_sm().text_color(root.theme.fg).child(hit.title))
                        .child(
                            div()
                                .text_xs()
                                .text_color(root.theme.dim)
                                .child(hit.snippet),
                        )
                })),
        )
        .when(
            !query.trim().is_empty() && root.sidebar_search_results.is_empty(),
            |el| {
                el.child(
                    div()
                        .p(px(8.0))
                        .text_sm()
                        .text_color(root.theme.muted)
                        .child(if root.sidebar_search_pending {
                            "Searching…"
                        } else {
                            "No matching notes. Try a different word or search by title."
                        }),
                )
            },
        )
        .when(root.sidebar_search_has_more, |el| {
            el.child(
                secondary_button(
                    "sidebar-search-load-more",
                    if root.sidebar_search_pending {
                        "Loading…"
                    } else {
                        "Load more results"
                    },
                    root.theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.load_more_search_results(true, cx))),
            )
        })
}

fn render_tags(root: &mut NodusRoot, cx: &mut Context<NodusRoot>) -> impl IntoElement {
    if let Some(selected) = root.selected_tag.clone() {
        let notes = root
            .runtime
            .as_ref()
            .and_then(|rt| rt.index.tags().get(&selected).cloned())
            .unwrap_or_default();
        return div()
            .id("tag-notes")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p(px(8.0))
            .child(
                div()
                    .id("tag-back")
                    .px(px(8.0))
                    .py(px(7.0))
                    .rounded(px(5.0))
                    .text_sm()
                    .text_color(root.theme.accent)
                    .cursor_pointer()
                    .hover(|s| s.bg(root.theme.surface_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_tag = None;
                        cx.notify();
                    }))
                    .child(format!("←  #{selected}")),
            )
            .children(notes.into_iter().enumerate().map(|(idx, note)| {
                let selected_note = note.clone();
                div()
                    .id(("tag-note", idx))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(5.0))
                    .text_sm()
                    .text_color(root.theme.fg)
                    .cursor_pointer()
                    .hover(|s| s.bg(root.theme.surface_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_note(selected_note.clone(), true, window, cx)
                    }))
                    .child(note.title())
            }))
            .into_any_element();
    }
    let tags = root
        .runtime
        .as_ref()
        .map(|rt| {
            rt.index
                .tags()
                .iter()
                .map(|(tag, notes)| (tag.clone(), notes.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    div()
        .id("tags-list")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .p(px(8.0))
        .when(tags.is_empty(), |el| {
            el.child(
                div()
                    .p(px(8.0))
                    .text_sm()
                    .text_color(root.theme.muted)
                    .child("No tags yet. Add #topic to a note to organize it here."),
            )
        })
        .children(tags.into_iter().enumerate().map(|(idx, (tag, notes))| {
            let count = notes.len();
            div()
                .id(("tag-item", idx))
                .px(px(8.0))
                .py(px(7.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(root.theme.surface_hover))
                .child(
                    div()
                        .text_sm()
                        .text_color(root.theme.fg)
                        .child(format!("#{tag}")),
                )
                .child(badge(
                    count.to_string(),
                    root.theme.dim,
                    root.theme.surface_2,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_tag = Some(tag.clone());
                    cx.notify();
                }))
        }))
        .into_any_element()
}

fn render_file_explorer(root: &mut NodusRoot, cx: &mut Context<NodusRoot>) -> impl IntoElement {
    let filtering = !root.file_filter.trim().is_empty();
    let rows: Vec<TreeRow> = if !filtering {
        root.tree_rows.clone()
    } else {
        root.runtime
            .as_ref()
            .map(|runtime| {
                filter_tree(
                    runtime.workspace.tree(),
                    &root.expanded_folders,
                    &root.file_filter,
                )
            })
            .unwrap_or_default()
    };
    let selected_path = root.selected_entry.clone();
    let active_note_path = root.active_note().map(|n| n.as_path().to_path_buf());

    let count = rows.len();
    let view = cx.entity();

    div()
        .flex_1()
        .flex()
        .flex_col()
        .overflow_hidden()
        .when(root.file_filter_open || filtering, |el| {
            el.child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .child(root.file_filter_field.clone().into_any_element()),
            )
        })
        .child(if count == 0 {
            div()
                .flex_1()
                .p(px(16.0))
                .text_sm()
                .text_color(root.theme.muted)
                .child(if filtering {
                    "No matching files or folders. Try another name or clear the filter."
                } else {
                    "Create your first note with the + button or the New note command."
                })
                .into_any_element()
        } else {
            let theme = root.theme;
            let popup_open = root.popup_menu.is_some();
            let drag_source = root.drag_source.clone();
            let drag_target = root.drag_target.clone();
            uniform_list("explorer-tree", count, move |range, _window, _cx| {
                let mut items = Vec::with_capacity(range.len());
                for idx in range {
                    let row = &rows[idx];
                    let is_selected = selected_path.as_ref() == Some(&row.path);
                    let is_active = active_note_path.as_ref() == Some(&row.path);
                    items.push(render_tree_row(
                        idx,
                        row,
                        is_selected,
                        is_active,
                        theme,
                        popup_open,
                        view.clone(),
                        drag_source.clone(),
                        drag_target.clone(),
                    ));
                }
                items
            })
            .flex_1()
            .h_full()
            .into_any_element()
        })
}

#[allow(clippy::too_many_arguments)]
fn render_tree_row(
    idx: usize,
    row: &TreeRow,
    is_selected: bool,
    is_active: bool,
    theme: Theme,
    popup_open: bool,
    root_entity: gpui::Entity<NodusRoot>,
    drag_source: Option<PathBuf>,
    drag_target: Option<PathBuf>,
) -> impl IntoElement + use<> {
    let indent = px(8.0 + (row.depth as f32) * 14.0);
    let (icon_name, icon_color) = match row.kind {
        FileKind::Folder => (
            if row.expanded {
                "folder-open"
            } else {
                "folder"
            },
            if is_selected {
                theme.accent
            } else {
                theme.muted
            },
        ),
        FileKind::Note => ("file-text", if is_active { theme.fg } else { theme.dim }),
        FileKind::Image => ("image", theme.link),
        FileKind::Other => ("file", theme.dim),
    };

    let display_name: SharedString = if row.kind == FileKind::Note {
        row.name
            .strip_suffix(".md")
            .or_else(|| row.name.strip_suffix(".markdown"))
            .unwrap_or(&row.name)
            .to_string()
            .into()
    } else {
        row.name.clone().into()
    };

    let row_path: PathBuf = row.path.clone();
    let kind = row.kind;
    let is_drag_source = drag_source.as_ref() == Some(&row_path);
    let is_drag_target = drag_target.as_ref() == Some(&row_path);
    let can_drop_on = matches!(kind, FileKind::Folder) && drag_source.as_ref() != Some(&row_path);

    let root_entity_down = root_entity.clone();
    let root_entity_move = root_entity.clone();
    let root_entity_up = root_entity.clone();
    let root_entity_menu = root_entity.clone();
    let root_entity_options = root_entity.clone();
    let row_path_menu = row_path.clone();
    let row_path_options = row_path.clone();
    let group: SharedString = format!("explorer-row-{idx}").into();
    let row_path_down = row_path.clone();
    let row_path_move = row_path.clone();
    let row_path_up = row_path.clone();

    let entry_tip = row.path.to_string_lossy().into_owned();
    div()
        .id(("tree-row", idx))
        .when(!popup_open && drag_source.is_none(), |el| {
            el.tooltip(move |_, cx| {
                cx.new(|_| crate::app::components::LabelTooltip {
                    label: entry_tip.clone(),
                    theme,
                })
                .into()
            })
        })
        .group(group.clone())
        .w_full()
        .rounded(px(theme::CONTROL_RADIUS))
        .h(px(theme::ROW_HEIGHT))
        .pl(indent)
        .pr(px(8.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .bg(if is_drag_target && can_drop_on {
            theme.accent_soft
        } else if is_active {
            theme.row_active
        } else if is_selected {
            theme.surface_2
        } else {
            hsla(0.0, 0.0, 0.0, 0.0)
        })
        .hover(|s| {
            if is_active {
                s
            } else {
                s.bg(theme.surface_hover)
            }
        })
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            root_entity_menu.update(cx, |this, cx| {
                this.open_popup_menu(
                    MenuTarget::Entry {
                        path: row_path_menu.clone(),
                        kind,
                    },
                    event.position,
                    window,
                    cx,
                )
            });
        })
        .on_mouse_down(MouseButton::Left, move |_ev, _window, cx| {
            root_entity_down.update(cx, |this, cx| {
                this.drag_source = Some(row_path_down.clone());
                cx.notify();
            });
        })
        .on_mouse_move(move |_ev, _window, cx| {
            root_entity_move.update(cx, |this, cx| {
                if this.drag_source.is_some()
                    && this.drag_source.as_ref() != Some(&row_path_move)
                    && this.drag_target.as_ref() != Some(&row_path_move)
                {
                    this.drag_target = Some(row_path_move.clone());
                    cx.notify();
                }
            });
        })
        .on_mouse_up(MouseButton::Left, move |_ev, window, cx| {
            root_entity_up.update(cx, |this, cx| {
                let interaction = finish_tree_interaction(
                    &mut this.drag_source,
                    &mut this.drag_target,
                    &row_path_up,
                    kind,
                );
                cx.notify();
                match interaction {
                    TreeRowInteraction::Move { source, target } => {
                        this.pending_drag_source = Some(source);
                        this.pending_drag_target = Some(target);
                        this.modal = Some(ModalKind::ConfirmDragMove);
                    }
                    TreeRowInteraction::Activate => {
                        this.on_tree_row_clicked(&row_path_up, kind, window, cx);
                    }
                    TreeRowInteraction::None => {}
                }
            });
        })
        .child(if kind == FileKind::Folder {
            icon(
                if row.expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                12.0,
                theme.dim,
            )
            .into_any_element()
        } else {
            div().w(px(12.0)).into_any_element()
        })
        .child(icon(icon_name, 16.0, icon_color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_clamp(1)
                .text_ellipsis()
                .text_sm()
                .font_weight(if is_active {
                    super::typography::STRONG
                } else if kind == FileKind::Folder {
                    super::typography::MEDIUM
                } else {
                    super::typography::REGULAR
                })
                .text_color(if is_active || is_selected {
                    theme.fg
                } else if kind == FileKind::Folder {
                    theme.muted
                } else {
                    theme.dim
                })
                .child(display_name),
        )
        .child(
            icon_button_with_optional_tooltip(
                ("tree-options", idx),
                "more",
                "File and folder actions",
                !popup_open,
                false,
                theme,
            )
            .size(px(24.0))
            .opacity(0.0)
            .focus(|style| style.opacity(1.0))
            .group_hover(group, |style| style.opacity(1.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                root_entity_options.update(cx, |this, cx| {
                    this.open_popup_menu(
                        MenuTarget::Entry {
                            path: row_path_options.clone(),
                            kind,
                        },
                        event.position(),
                        window,
                        cx,
                    )
                });
            }),
        )
        .when(is_drag_source, |el| el.opacity(0.5))
}

#[cfg(test)]
mod layout_tests {
    use super::needs_overlay;

    #[test]
    fn temporary_sidebar_keeps_at_least_480_pixels_for_the_note() {
        assert!(!needs_overlay(240.0, 1280.0));
        assert!(!needs_overlay(240.0, 900.0));
        assert!(!needs_overlay(240.0, 728.0));
        assert!(needs_overlay(240.0, 727.0));
        assert!(needs_overlay(480.0, 900.0));
        assert!(needs_overlay(180.0, 480.0));
    }
}
