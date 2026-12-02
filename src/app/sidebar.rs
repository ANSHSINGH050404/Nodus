//! Workspace rail and sidebar: file explorer, search, tags, and entry actions.

use std::path::PathBuf;

use gpui::{Context, MouseButton, SharedString, Window, div, prelude::*, px, uniform_list};

use crate::app::{
    NodusRoot,
    actions::{DeleteSelected, NewFolder, NewNote, RefreshWorkspace, RenameSelected, ToggleGraph},
    assets::icon,
    components::{badge, empty_state, icon_button, secondary_button},
    state::{
        ModalKind, SidebarMode, TreeRow, TreeRowInteraction, filter_tree, finish_tree_interaction,
    },
    theme::{Theme, hsla},
};
use crate::workspace::FileKind;

pub fn render_sidebar(
    root: &mut NodusRoot,
    _window: &mut Window,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let width = root.sidebar_width;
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
                    .w(px(4.0))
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
    let mode_button = |id: &'static str, target: SidebarMode, glyph: &'static str| {
        let active = mode == target;
        div()
            .id(id)
            .w(px(34.0))
            .h(px(34.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(if active { theme.surface_2 } else { theme.bg })
            .text_color(if active { theme.accent } else { theme.muted })
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_hover).text_color(theme.fg))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_sidebar_mode(target, window, cx);
            }))
            .child(icon(
                glyph,
                17.0,
                if active { theme.accent } else { theme.muted },
            ))
    };

    div()
        .w(px(46.0))
        .h_full()
        .py(px(8.0))
        .bg(theme.bg)
        .border_r_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(5.0))
        .child(mode_button("rail-files", SidebarMode::Files, "folder"))
        .child(mode_button("rail-search", SidebarMode::Search, "search"))
        .child(mode_button("rail-tags", SidebarMode::Tags, "tag"))
        .child(div().w(px(26.0)).h(px(1.0)).my(px(3.0)).bg(theme.border))
        .child(
            div()
                .id("rail-graph")
                .w(px(34.0))
                .h(px(34.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(if root.graph_open {
                    theme.accent_soft
                } else {
                    theme.bg
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_graph(&ToggleGraph, window, cx);
                }))
                .child(icon(
                    "network",
                    17.0,
                    if root.graph_open {
                        theme.accent
                    } else {
                        theme.muted
                    },
                )),
        )
}

fn render_sidebar_header(
    root: &NodusRoot,
    mode: SidebarMode,
    has_workspace: bool,
    cx: &mut Context<NodusRoot>,
) -> impl IntoElement {
    let heading = match mode {
        SidebarMode::Files => "FILE EXPLORER",
        SidebarMode::Search => "SEARCH",
        SidebarMode::Tags => "TAGS",
    };

    div()
        .h(px(42.0))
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
                            icon_button("btn-new-note", "plus", false, root.theme).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.open_new_note_modal(&NewNote, window, cx);
                                }),
                            ),
                        )
                        .child(
                            icon_button("btn-new-folder", "folder-plus", false, root.theme)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_new_folder_modal(&NewFolder, window, cx);
                                })),
                        )
                        .child(
                            icon_button("btn-refresh-ws", "refresh", false, root.theme).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.refresh_workspace(&RefreshWorkspace, window, cx);
                                }),
                            ),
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
                .text_xs()
                .text_color(root.theme.dim)
                .child(if query.trim().is_empty() {
                    "Search titles and note contents".to_string()
                } else {
                    format!("{} results", hits.len())
                }),
        )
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
        }))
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
    let has_selection = selected_path.is_some();

    let count = rows.len();
    let view = cx.entity();

    div()
        .flex_1()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .child(root.file_filter_field.clone().into_any_element()),
        )
        .when(has_selection, |el| {
            let sel_label = selected_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            el.child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .bg(root.theme.surface_2)
                    .border_b_1()
                    .border_color(root.theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_xs()
                            .text_color(root.theme.muted)
                            .child(sel_label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                icon_button("sel-rename", "edit", false, root.theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.open_rename_selected_modal(
                                            &RenameSelected,
                                            window,
                                            cx,
                                        );
                                    }),
                                ),
                            )
                            .child(
                                icon_button("sel-reveal", "external-link", false, root.theme)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reveal_selected(cx);
                                    })),
                            )
                            .child(
                                icon_button("sel-delete", "trash", false, root.theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.open_delete_selected_modal(
                                            &DeleteSelected,
                                            window,
                                            cx,
                                        );
                                    }),
                                ),
                            ),
                    ),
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
                    "This workspace is empty. Click + to create your first note."
                })
                .into_any_element()
        } else {
            let theme = root.theme;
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
    let row_path_down = row_path.clone();
    let row_path_move = row_path.clone();
    let row_path_up = row_path.clone();

    div()
        .id(("tree-row", idx))
        .h(px(26.0))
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
        .on_mouse_down(MouseButton::Left, move |_ev, _window, cx| {
            root_entity_down.update(cx, |this, cx| {
                this.drag_source = Some(row_path_down.clone());
                cx.notify();
            });
        })
        .on_mouse_move(move |_ev, _window, cx| {
            if drag_source.as_ref() != Some(&row_path_move) {
                root_entity_move.update(cx, |this, cx| {
                    this.drag_target = Some(row_path_move.clone());
                    cx.notify();
                });
            }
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
                .text_color(if is_active {
                    theme.fg
                } else if kind == FileKind::Other {
                    theme.dim
                } else {
                    theme.muted
                })
                .child(display_name),
        )
        .when(kind == FileKind::Folder && row.note_count > 0, |el| {
            el.child(badge(
                row.note_count.to_string(),
                theme.dim,
                theme.surface_2,
            ))
        })
        .when(is_drag_source, |el| el.opacity(0.5))
}
