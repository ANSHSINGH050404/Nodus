//! Workspace rail and sidebar: file explorer, search, tags, and entry actions.

use std::path::PathBuf;

use gpui::{Context, MouseButton, SharedString, Window, div, prelude::*, px, uniform_list};

use crate::app::{
    NodusRoot,
    actions::{NewFolder, NewNote, RefreshWorkspace, ToggleGraph},
    assets::icon,
    components::{
        badge, empty_state, icon_button_with_optional_tooltip, icon_button_with_tooltip,
        secondary_button,
    },
    menus::MenuTarget,
    state::{
        ModalKind, SidebarMode, TreeRow, TreeRowInteraction, filter_tree, finish_tree_interaction,
    },
    theme::{Theme, hsla},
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

pub fn render_sidebar(
    root: &mut NodusRoot,
    window: &mut Window,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let width = fitted_sidebar_width(root.sidebar_width, f32::from(window.viewport_size().width));
    let has_workspace = root.runtime.is_some();
    let mode = root.sidebar_mode;

    div()
        .flex()
        .h_full()
        .flex_shrink_0()
        .child(render_activity_rail(root, mode, cx))
        .when(root.sidebar_open, |el| {
            el.child(
                div()
                    .w(px(width))
                    .h_full()
                    .bg(root.theme.surface)
                    .border_r_1()
                    .border_color(root.theme.border)
                    .flex()
                    .flex_col()
                    .child(render_sidebar_header(root, mode, has_workspace, cx))
                    .child(render_sidebar_body(root, mode, cx)),
            )
            .child(
                div()
                    .id("sidebar-resizer")
                    .w(px(crate::app::theme::SPACE_1))
                    .h_full()
                    .cursor_col_resize()
                    .hover(|s| s.bg(root.theme.accent_dim))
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

fn render_activity_rail(
    root: &NodusRoot,
    mode: SidebarMode,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let theme = root.theme;
    let mode_button = |id: &'static str,
                       target: SidebarMode,
                       glyph: &'static str,
                       label: &'static str| {
        div()
            .id(id)
            .tab_index(0)
            .key_context("NodusControl")
            .border_1()
            .border_color(hsla(0.0, 0.0, 0.0, 0.0))
            .focus(|style| style.border_color(theme.fg))
            .w_full()
            .min_h(px(44.0))
            .rounded(px(5.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .cursor_pointer()
            .when(mode == target && root.sidebar_open, |el| {
                el.bg(theme.accent_soft)
            })
            .hover(|style| style.bg(theme.surface_hover))
            .child(icon(
                glyph,
                16.0,
                if mode == target && root.sidebar_open {
                    theme.accent
                } else {
                    theme.muted
                },
            ))
            .when(root.sidebar_open, |el| {
                el.child(div().text_xs().text_color(theme.muted).child(label))
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.set_sidebar_mode(target, window, cx)),
            )
    };
    div()
        .w(px(crate::app::theme::RAIL_WIDTH))
        .h_full()
        .py(px(7.0))
        .bg(theme.surface)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(5.0))
        .child(mode_button(
            "rail-files",
            SidebarMode::Files,
            "folder",
            "Files",
        ))
        .child(mode_button(
            "rail-search",
            SidebarMode::Search,
            "search",
            "Search",
        ))
        .child(mode_button("rail-tags", SidebarMode::Tags, "tag", "Tags"))
        .child(rail_button(
            "rail-graph",
            "network",
            "Graph",
            root.graph_open,
            theme,
            cx,
            |this, window, cx| this.toggle_graph(&ToggleGraph, window, cx),
        ))
        .child(div().flex_1())
        .child(rail_button(
            "rail-bookmarks",
            "bookmark",
            "Bookmarks",
            false,
            theme,
            cx,
            |this, window, cx| this.show_bookmarks(window, cx),
        ))
        .child(rail_button(
            "rail-settings",
            "settings",
            "Settings",
            false,
            theme,
            cx,
            |this, window, cx| this.show_settings(window, cx),
        ))
}

/// Labeled activity-rail button: icon over a caption, accent when active.
/// The caption keeps first-run discoverability without relying on tooltips.
fn rail_button<F>(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    active: bool,
    theme: Theme,
    cx: &mut Context<NodusRoot>,
    handler: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&mut NodusRoot, &mut Window, &mut Context<NodusRoot>) + 'static,
{
    div()
        .id(id)
        .tab_index(0)
        .key_context("NodusControl")
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.0))
        .focus(|style| style.border_color(theme.fg))
        .w_full()
        .min_h(px(44.0))
        .rounded(px(5.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(3.0))
        .cursor_pointer()
        .when(active, |el| el.bg(theme.accent_soft))
        .hover(|style| style.bg(theme.surface_hover))
        .child(icon(
            glyph,
            16.0,
            if active { theme.accent } else { theme.muted },
        ))
        .child(div().text_xs().text_color(theme.muted).child(label))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
}

fn render_sidebar_header(
    root: &NodusRoot,
    mode: SidebarMode,
    has_workspace: bool,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let heading = match mode {
        SidebarMode::Files => "Files",
        SidebarMode::Search => "Search",
        SidebarMode::Tags => "Tags",
    };

    div()
        .h(px(crate::app::theme::HEADER_HEIGHT))
        .px(px(12.0))
        .border_b_1()
        .border_color(root.theme.border)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(root.theme.muted)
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
                            .on_click(cx.listener(
                                |this, _, window, cx| this.toggle_file_filter(window, cx),
                            )),
                        )
                        .child(
                            icon_button_with_tooltip(
                                "btn-refresh-ws",
                                "refresh",
                                "Refresh workspace",
                                false,
                                root.theme,
                            )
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
                    let note = hit.note.clone();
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
                            this.open_note(note.clone(), true, window, cx)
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
                        .child("No matching notes. Try a different word or search by title."),
                )
            },
        )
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
        FileKind::Note => (
            "file-text",
            if is_active { theme.accent } else { theme.muted },
        ),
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

    div()
        .id(("tree-row", idx))
        .group(group.clone())
        .w_full()
        .rounded(px(4.0))
        .h(px(crate::app::theme::ROW_HEIGHT))
        .pl(indent)
        .pr(px(8.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .bg(if (is_drag_target && can_drop_on) || is_active {
            theme.accent_soft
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
        .child(icon(icon_name, 14.0, icon_color))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_sm()
                .font_weight(if is_active || kind == FileKind::Folder {
                    gpui::FontWeight::MEDIUM
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if kind == FileKind::Other && !is_active {
                    theme.muted
                } else {
                    theme.fg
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

// Fit the current window without replacing the user's saved panel width.
fn fitted_sidebar_width(preferred: f32, viewport: f32) -> f32 {
    use crate::app::theme::{MIN_CONTENT_WIDTH, RAIL_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
    preferred
        .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
        .min((viewport - RAIL_WIDTH - MIN_CONTENT_WIDTH).max(SIDEBAR_MIN_WIDTH))
}

#[cfg(test)]
mod layout_tests {
    use super::fitted_sidebar_width;

    #[test]
    fn compact_windows_leave_room_for_the_note_without_losing_panel_preferences() {
        assert_eq!(fitted_sidebar_width(232.0, 720.0), 184.0);
        assert_eq!(fitted_sidebar_width(232.0, 1280.0), 232.0);
        assert_eq!(fitted_sidebar_width(480.0, 1280.0), 480.0);
        assert_eq!(fitted_sidebar_width(232.0, 480.0), 180.0);
    }
}
