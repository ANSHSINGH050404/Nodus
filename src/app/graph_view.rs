use super::*;
use crate::graph::Point as GraphPoint;

#[derive(Clone, Default)]
pub(super) enum GraphGesture {
    #[default]
    Idle,
    PressedNode {
        note: NoteId,
        origin: gpui::Point<gpui::Pixels>,
    },
    DraggingNode {
        note: NoteId,
        offset: GraphPoint,
    },
    Panning {
        last: gpui::Point<gpui::Pixels>,
    },
}

#[derive(Clone, Copy)]
struct Camera {
    width: f32,
    height: f32,
    scale: f32,
    x: f32,
    y: f32,
}

impl Camera {
    fn screen(self, point: GraphPoint) -> (f32, f32) {
        (point.x * self.scale + self.x, point.y * self.scale + self.y)
    }

    fn world(self, x: f32, y: f32) -> GraphPoint {
        GraphPoint::new((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
}

fn pan_for_zoom_at(
    pan: (f32, f32),
    old_zoom: f32,
    new_zoom: f32,
    pointer_from_center: (f32, f32),
) -> (f32, f32) {
    let ratio = new_zoom / old_zoom;
    (
        pointer_from_center.0 - (pointer_from_center.0 - pan.0) * ratio,
        pointer_from_center.1 - (pointer_from_center.1 - pan.1) * ratio,
    )
}

impl NodusRoot {
    fn open_graph_note(&mut self, note: NoteId, window: &mut Window, cx: &mut Context<Self>) {
        self.graph_release(cx);
        self.graph_hovered = None;
        self.graph_open = false;
        self.open_note(note, true, window, cx);
        if self
            .active_tab_item()
            .and_then(|tab| tab.note())
            .is_some_and(|tab| tab.reading)
        {
            window.focus(&self.focus_handle);
        } else if let Some(editor) = self
            .active_tab
            .as_ref()
            .and_then(|key| self.editor_for_tab_key(key))
        {
            window.focus(&editor.read(cx).focus_handle(cx));
        }
    }

    fn graph_camera(&self) -> Camera {
        let bounds = self.graph_viewport.get();
        let width = f32::from(bounds.size.width).max(240.0);
        let height = f32::from(bounds.size.height).max(200.0);
        let scale = ((width.min(height) - 80.0) / 1000.0).max(0.05) * self.graph_camera_zoom;
        Camera {
            width,
            height,
            scale,
            x: width * 0.5 - 500.0 * scale + self.graph_camera_pan.0,
            y: height * 0.5 - 500.0 * scale + self.graph_camera_pan.1,
        }
    }

    fn graph_world_pointer(&self, position: gpui::Point<gpui::Pixels>) -> GraphPoint {
        let origin = self.graph_viewport.get().origin;
        self.graph_camera().world(
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        )
    }

    fn graph_pointer_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        match self.graph_gesture.clone() {
            GraphGesture::PressedNode { note, origin } => {
                let dx = f32::from(event.position.x - origin.x);
                let dy = f32::from(event.position.y - origin.y);
                if dx * dx + dy * dy >= 16.0 {
                    let pointer = self.graph_world_pointer(origin);
                    let current = self.graph_simulation.position(&note).unwrap_or(pointer);
                    let offset = GraphPoint::new(current.x - pointer.x, current.y - pointer.y);
                    let point = self.graph_world_pointer(event.position);
                    self.graph_simulation.set_dragged(Some((
                        note.clone(),
                        GraphPoint::new(point.x + offset.x, point.y + offset.y),
                    )));
                    self.graph_gesture = GraphGesture::DraggingNode { note, offset };
                    self.graph_suppress_click = true;
                    cx.notify();
                }
            }
            GraphGesture::DraggingNode { note, offset } => {
                let point = self.graph_world_pointer(event.position);
                self.graph_simulation.set_dragged(Some((
                    note,
                    GraphPoint::new(point.x + offset.x, point.y + offset.y),
                )));
                cx.notify();
            }
            GraphGesture::Panning { last } => {
                let dx = f32::from(event.position.x - last.x);
                let dy = f32::from(event.position.y - last.y);
                self.graph_pan.0 += dx;
                self.graph_pan.1 += dy;
                self.graph_camera_pan.0 += dx;
                self.graph_camera_pan.1 += dy;
                self.graph_gesture = GraphGesture::Panning {
                    last: event.position,
                };
                cx.notify();
            }
            GraphGesture::Idle => {}
        }
    }

    fn graph_release(&mut self, cx: &mut Context<Self>) {
        if matches!(self.graph_gesture, GraphGesture::DraggingNode { .. }) {
            self.graph_simulation.set_dragged(None);
        }
        self.graph_gesture = GraphGesture::Idle;
        cx.notify();
    }

    fn fit_graph(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = &self.graph_cache else {
            return;
        };
        let points: Vec<_> = graph
            .nodes
            .iter()
            .filter_map(|node| self.graph_simulation.position(&node.note))
            .collect();
        if points.is_empty() {
            return;
        }
        let (min_x, max_x, min_y, max_y) = points.iter().fold(
            (f32::MAX, f32::MIN, f32::MAX, f32::MIN),
            |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
        );
        let camera = self.graph_camera();
        let scale = ((camera.width - 120.0) / (max_x - min_x).max(100.0))
            .min((camera.height - 100.0) / (max_y - min_y).max(100.0))
            .max(0.05);
        let base = ((camera.width.min(camera.height) - 80.0) / 1000.0).max(0.05);
        self.graph_zoom = (scale / base).clamp(0.15, 5.0);
        let scale = self.graph_zoom * base;
        self.graph_pan = (
            (500.0 - (min_x + max_x) * 0.5) * scale,
            (500.0 - (min_y + max_y) * 0.5) * scale,
        );
        cx.notify();
    }

    pub(super) fn render_graph_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let runtime = self.runtime.as_ref().expect("graph requires a workspace");
        let revision = runtime.index.links_revision();
        let active = self.active_note().cloned();
        if self.graph_cache.is_none()
            || self.graph_cache_revision != revision
            || self.graph_cache_local != self.graph_local
            || (self.graph_local && self.graph_cache_active != active)
        {
            let mut graph = Graph::build(runtime.index.links());
            if self.graph_local {
                graph = active
                    .as_ref()
                    .map(|note| graph.local(note, self.graph_depth.clamp(1, 3)))
                    .unwrap_or_default();
            }
            self.graph_total_nodes = graph.nodes.len();
            graph.nodes.truncate(500);
            let visible: HashSet<_> = graph.nodes.iter().map(|node| node.note.clone()).collect();
            graph
                .edges
                .retain(|edge| visible.contains(&edge.source) && visible.contains(&edge.target));
            self.graph_simulation.reconcile(&graph);
            if self
                .graph_selected
                .as_ref()
                .is_some_and(|note| !graph.contains(note))
            {
                self.graph_selected = None;
            }
            self.graph_cache = Some(graph);
            self.graph_cache_revision = revision;
            self.graph_cache_local = self.graph_local;
            self.graph_cache_active = active;
        }

        let now = Instant::now();
        let elapsed = now
            .duration_since(self.graph_last_tick)
            .as_secs_f32()
            .min(0.05);
        self.graph_last_tick = now;
        let moving = if window.is_window_active() {
            self.graph_simulation.step(elapsed)
        } else {
            false
        };
        let ease = 1.0 - (-16.0 * elapsed).exp();
        self.graph_camera_zoom += (self.graph_zoom - self.graph_camera_zoom) * ease;
        self.graph_camera_pan.0 += (self.graph_pan.0 - self.graph_camera_pan.0) * ease;
        self.graph_camera_pan.1 += (self.graph_pan.1 - self.graph_camera_pan.1) * ease;
        let camera_moving = (self.graph_zoom - self.graph_camera_zoom).abs() > 0.0001
            || (self.graph_pan.0 - self.graph_camera_pan.0).abs() > 0.05
            || (self.graph_pan.1 - self.graph_camera_pan.1).abs() > 0.05;
        if !camera_moving {
            self.graph_camera_zoom = self.graph_zoom;
            self.graph_camera_pan = self.graph_pan;
        }
        if window.is_window_active() && (moving || camera_moving) {
            window.request_animation_frame();
        }
        let camera = self.graph_camera();
        let graph = self.graph_cache.as_ref().unwrap();
        let focused = self.graph_hovered.as_ref().or(self.graph_selected.as_ref());
        let neighbors: HashSet<_> = focused
            .map(|note| graph.neighbors(note).into_iter().cloned().collect())
            .unwrap_or_default();
        let theme = self.theme;
        let edges: Vec<_> = graph
            .edges
            .iter()
            .filter_map(|edge| {
                let a = camera.screen(self.graph_simulation.position(&edge.source)?);
                let b = camera.screen(self.graph_simulation.position(&edge.target)?);
                let hot = focused.is_some_and(|note| note == &edge.source || note == &edge.target);
                Some((a, b, hot))
            })
            .collect();
        let mut elements = Vec::new();
        let mut label_candidates = Vec::new();
        let mut node_obstacles = Vec::new();
        for (index, node) in graph.nodes.iter().enumerate() {
            let Some(position) = self.graph_simulation.position(&node.note) else {
                continue;
            };
            let (x, y) = camera.screen(position);
            let radius = if node.degree == 0 {
                2.4
            } else {
                (3.5 + (node.degree as f32).sqrt() * 1.2).min(10.0)
            } * self.graph_camera_zoom.sqrt().clamp(0.7, 1.6);
            node_obstacles.push((
                x - radius - 2.0,
                y - radius - 2.0,
                radius * 2.0 + 4.0,
                radius * 2.0 + 4.0,
            ));
            let selected = self.graph_selected.as_ref() == Some(&node.note);
            let hot = focused == Some(&node.note);
            let related = neighbors.contains(&node.note);
            let dimmed = focused.is_some() && !hot && !related && !selected;
            let note = node.note.clone();
            let click_note = note.clone();
            let hover_note = note.clone();
            elements.push(
                div()
                    .id(("graph-node", index))
                    .absolute()
                    .left(px(x - radius - 4.0))
                    .top(px(y - radius - 4.0))
                    .w(px(radius * 2.0 + 8.0))
                    .h(px(radius * 2.0 + 8.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            this.graph_selected = Some(note.clone());
                            this.graph_suppress_click = false;
                            this.graph_gesture = GraphGesture::PressedNode {
                                note: note.clone(),
                                origin: event.position,
                            };
                            window.focus(&this.graph_focus);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            if event.click_count() >= 2 && !this.graph_suppress_click {
                                this.open_graph_note(click_note.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.graph_hovered = Some(hover_note.clone());
                        } else if this.graph_hovered.as_ref() == Some(&hover_note) {
                            this.graph_hovered = None;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(radius * 2.0))
                            .h(px(radius * 2.0))
                            .rounded_full()
                            .bg(if selected || hot {
                                theme.accent
                            } else {
                                theme.fg.opacity(if related {
                                    0.85
                                } else if node.degree == 0 {
                                    0.28
                                } else {
                                    0.65
                                })
                            })
                            .when(dimmed, |node| node.opacity(0.25))
                            .when(selected, |node| {
                                node.border_2().border_color(theme.accent.opacity(0.4))
                            }),
                    )
                    .into_any_element(),
            );
            let priority = if hot {
                0
            } else if selected {
                1
            } else if related {
                2
            } else {
                3
            };
            label_candidates.push((priority, usize::MAX - node.degree, index, x, y, radius));
        }
        label_candidates.sort_by_key(|candidate| (candidate.0, candidate.1, candidate.2));
        let mut occupied: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut title_counts = HashMap::new();
        for node in &graph.nodes {
            *title_counts.entry(node.title.as_str()).or_insert(0usize) += 1;
        }
        let overview = self.graph_camera_zoom < 1.6;
        let label_budget = ((camera.width * camera.height / 50_000.0) as usize).clamp(6, 18);
        let mut overview_labels = 0;
        for (priority, _, index, x, y, radius) in label_candidates {
            let node = &graph.nodes[index];
            if overview && priority == 3 && (node.degree < 2 || overview_labels >= label_budget) {
                continue;
            }
            let title = if title_counts[node.title.as_str()] > 1 {
                node.note.as_path().with_extension("").display().to_string()
            } else {
                node.title.clone()
            };
            let text = if priority <= 1 {
                title
            } else {
                clipped_title(&title)
            };
            let width = (text.chars().count() as f32 * 7.0 + 8.0)
                .clamp(40.0, if priority <= 1 { 320.0 } else { 190.0 });
            let placement = LabelPlacement {
                x,
                y,
                radius,
                width,
                focused: priority <= 1,
            }
            .place(camera, &occupied, &node_obstacles);
            if let Some((lx, ly)) = placement {
                if priority == 3 {
                    overview_labels += 1;
                }
                occupied.push((lx - 3.0, ly - 2.0, width + 6.0, 22.0));
                elements.push(
                    div()
                        .absolute()
                        .left(px(lx))
                        .top(px(ly))
                        .w(px(width))
                        .h(px(18.0))
                        .text_xs()
                        .line_height(px(18.0))
                        .truncate()
                        .text_color(if priority <= 1 {
                            theme.fg
                        } else {
                            theme.muted.opacity(if focused.is_some() && priority > 2 {
                                0.4
                            } else {
                                1.0
                            })
                        })
                        .when(priority <= 1, |label| label.bg(theme.bg.opacity(0.94)))
                        .child(text)
                        .into_any_element(),
                );
            }
        }

        let compact_button = |id, label: &str, selected| {
            secondary_button(id, label, theme)
                .min_h_0()
                .h(px(26.0))
                .py_0()
                .px(px(10.0))
                .text_xs()
                .rounded(px(4.0))
                .border_color(theme::hsla(0.0, 0.0, 0.0, 0.0))
                .bg(if selected {
                    theme.overlay
                } else {
                    theme::hsla(0.0, 0.0, 0.0, 0.0)
                })
                .text_color(if selected { theme.fg } else { theme.muted })
        };
        let header = div()
            .min_h(px(40.0))
            .flex_shrink_0()
            .px(px(16.0))
            .py(px(4.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child("Graph"),
                    )
                    .child(div().text_xs().text_color(theme.muted).child(
                        if self.graph_total_nodes > graph.nodes.len() {
                            format!(
                                "{} of {} notes · {} links",
                                graph.nodes.len(),
                                self.graph_total_nodes,
                                graph.edges.len()
                            )
                        } else {
                            format!("{} notes · {} links", graph.nodes.len(), graph.edges.len())
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(self.graph_local, |controls| {
                        controls.children((1..=3).map(|depth| {
                            secondary_button(("graph-depth", depth), depth.to_string(), theme)
                                .min_h_0()
                                .h(px(26.0))
                                .py_0()
                                .px(px(8.0))
                                .text_xs()
                                .bg(if self.graph_depth == depth {
                                    theme.surface_2
                                } else {
                                    theme.bg
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.graph_depth = depth;
                                    this.graph_cache = None;
                                    cx.notify();
                                }))
                        }))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .p(px(2.0))
                            .rounded(px(5.0))
                            .bg(theme.surface_2)
                            .child(
                                compact_button("graph-local", "Local", self.graph_local).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.graph_local = true;
                                        this.graph_cache = None;
                                        window.focus(&this.graph_focus);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                compact_button("graph-global", "Global", !self.graph_local)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.graph_local = false;
                                        this.graph_cache = None;
                                        window.focus(&this.graph_focus);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        compact_button("graph-fit", "Fit", false)
                            .on_click(cx.listener(|this, _, _, cx| this.fit_graph(cx))),
                    )
                    .child(
                        icon_button_with_tooltip("graph-close", "x", "Close graph", false, theme)
                            .size(px(28.0))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_graph(&ToggleGraph, window, cx)
                            })),
                    ),
            );

        let viewport = self.graph_viewport.clone();
        let has_focus = focused.is_some();
        let canvas = div()
            .id("graph-canvas")
            .key_context("NodusGraph")
            .track_focus(&self.graph_focus)
            .tab_index(0)
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(theme.bg)
            .cursor(if matches!(self.graph_gesture, GraphGesture::Idle) {
                gpui::CursorStyle::OpenHand
            } else {
                gpui::CursorStyle::ClosedHand
            })
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => {
                        if let Some(note) = this.graph_selected.clone() {
                            this.open_graph_note(note, window, cx);
                        }
                    }
                    "escape" => {
                        this.graph_selected = None;
                        this.graph_hovered = None;
                        this.graph_release(cx);
                    }
                    "left" | "right" | "up" | "down" => {
                        if let Some(graph) = &this.graph_cache {
                            if !graph.nodes.is_empty() {
                                let index = this
                                    .graph_selected
                                    .as_ref()
                                    .and_then(|note| {
                                        graph.nodes.iter().position(|node| &node.note == note)
                                    })
                                    .unwrap_or(0);
                                let backwards =
                                    matches!(event.keystroke.key.as_str(), "left" | "up");
                                let index = if backwards {
                                    (index + graph.nodes.len() - 1) % graph.nodes.len()
                                } else {
                                    (index + 1) % graph.nodes.len()
                                };
                                this.graph_selected = Some(graph.nodes[index].note.clone());
                                cx.notify();
                            }
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.graph_gesture = GraphGesture::Panning {
                        last: event.position,
                    };
                    this.graph_selected = None;
                    window.focus(&this.graph_focus);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event, _, cx| this.graph_pointer_move(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.graph_release(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.graph_release(cx)),
            )
            .on_scroll_wheel(cx.listener(|this, event: &gpui::ScrollWheelEvent, _, cx| {
                let delta = match event.delta {
                    gpui::ScrollDelta::Lines(point) => point.y * 24.0,
                    gpui::ScrollDelta::Pixels(point) => f32::from(point.y),
                };
                if delta.abs() < f32::EPSILON {
                    return;
                }
                let old = this.graph_zoom;
                let new = (old * (-delta * 0.0025).exp()).clamp(0.15, 5.0);
                let bounds = this.graph_viewport.get();
                let x = f32::from(event.position.x - bounds.origin.x)
                    - f32::from(bounds.size.width) * 0.5;
                let y = f32::from(event.position.y - bounds.origin.y)
                    - f32::from(bounds.size.height) * 0.5;
                this.graph_pan = pan_for_zoom_at(this.graph_pan, old, new, (x, y));
                this.graph_zoom = new;
                cx.notify();
                cx.stop_propagation();
            }))
            .child(
                canvas(
                    move |bounds, window, _| {
                        if viewport.replace(bounds) != bounds {
                            window.request_animation_frame();
                        }
                    },
                    move |bounds, _, window, _| {
                        for (a, b, hot) in &edges {
                            let mut path = PathBuilder::stroke(px(if *hot { 1.4 } else { 1.0 }));
                            path.move_to(point(
                                bounds.origin.x + px(a.0),
                                bounds.origin.y + px(a.1),
                            ));
                            path.line_to(point(
                                bounds.origin.x + px(b.0),
                                bounds.origin.y + px(b.1),
                            ));
                            if let Ok(path) = path.build() {
                                window.paint_path(
                                    path,
                                    if *hot {
                                        theme.accent.opacity(0.7)
                                    } else {
                                        theme.muted.opacity(if has_focus { 0.08 } else { 0.28 })
                                    },
                                );
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(elements)
            .when(graph.nodes.is_empty(), |element| {
                element.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(theme.muted)
                        .child("No notes in this graph. Choose Global or add a linked note."),
                )
            })
            .child(
                div()
                    .absolute()
                    .bottom(px(10.0))
                    .left(px(14.0))
                    .text_xs()
                    .text_color(theme.muted)
                    .child(
                        "Drag notes to arrange · Scroll to zoom · Double-click or Enter to open",
                    ),
            );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(canvas)
    }
}

struct LabelPlacement {
    x: f32,
    y: f32,
    radius: f32,
    width: f32,
    focused: bool,
}

impl LabelPlacement {
    fn place(
        self,
        camera: Camera,
        occupied: &[(f32, f32, f32, f32)],
        nodes: &[(f32, f32, f32, f32)],
    ) -> Option<(f32, f32)> {
        let Self {
            x,
            y,
            radius,
            width,
            focused,
        } = self;
        let candidates = [
            (x + radius + 6.0, y - 9.0),
            (x - radius - 6.0 - width, y - 9.0),
            (x - width * 0.5, y + radius + 5.0),
            (x - width * 0.5, y - radius - 23.0),
        ];
        candidates
            .into_iter()
            .find(|&(lx, ly)| {
                let rect = (lx, ly, width, 18.0);
                lx >= 8.0
                    && ly >= 8.0
                    && lx + width <= camera.width - 8.0
                    && ly + 18.0 <= camera.height - 8.0
                    && !occupied.iter().any(|other| overlaps(rect, *other))
                    && !nodes.iter().any(|other| overlaps(rect, *other))
            })
            .or_else(|| {
                focused.then_some((
                    (x + radius + 6.0).clamp(8.0, (camera.width - width - 8.0).max(8.0)),
                    y.clamp(8.0, camera.height - 26.0),
                ))
            })
    }
}

fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

fn clipped_title(title: &str) -> String {
    if title.chars().count() <= 26 {
        title.to_string()
    } else {
        format!("{}…", title.chars().take(25).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_labels_do_not_cover_nodes_or_each_other() {
        let camera = Camera {
            width: 800.0,
            height: 600.0,
            scale: 1.0,
            x: 0.0,
            y: 0.0,
        };
        let points: Vec<_> = (0..73)
            .map(|i| (50.0 + (i % 9) as f32 * 80.0, 40.0 + (i / 9) as f32 * 60.0))
            .collect();
        let obstacles: Vec<_> = points
            .iter()
            .map(|&(x, y)| (x - 7.0, y - 7.0, 14.0, 14.0))
            .collect();
        let mut labels = Vec::new();
        for (x, y) in points {
            if let Some((x, y)) = (LabelPlacement {
                x,
                y,
                radius: 5.0,
                width: 150.0,
                focused: false,
            })
            .place(camera, &labels, &obstacles)
            {
                let rect = (x, y, 150.0, 18.0);
                assert!(!obstacles.iter().any(|other| overlaps(rect, *other)));
                assert!(!labels.iter().any(|other| overlaps(rect, *other)));
                assert!(x >= 8.0 && x + 150.0 <= camera.width - 8.0);
                assert!(y >= 8.0 && y + 18.0 <= camera.height - 8.0);
                labels.push((x - 3.0, y - 2.0, 156.0, 22.0));
            }
        }
        assert!(
            labels.len() >= 8,
            "dense graph should still have readable labels"
        );
    }

    #[test]
    fn focused_label_stays_visible_when_all_normal_positions_are_blocked() {
        let camera = Camera {
            width: 400.0,
            height: 300.0,
            scale: 1.0,
            x: 0.0,
            y: 0.0,
        };
        let placement = LabelPlacement {
            x: 200.0,
            y: 150.0,
            radius: 8.0,
            width: 120.0,
            focused: true,
        };
        let point = placement
            .place(camera, &[(0.0, 0.0, 400.0, 300.0)], &[])
            .expect("a focused note must keep a readable label");
        assert!(point.0 >= 8.0 && point.0 + 120.0 <= camera.width - 8.0);
        assert!(point.1 >= 8.0 && point.1 + 18.0 <= camera.height - 8.0);
    }

    #[test]
    fn zoom_at_pointer_keeps_the_same_world_point_under_cursor() {
        let camera = Camera {
            width: 800.0,
            height: 600.0,
            scale: 0.8,
            x: 130.0,
            y: -20.0,
        };
        let pointer = (312.0, 237.0);
        let world_before = camera.world(pointer.0, pointer.1);
        let pan = (
            camera.x - camera.width * 0.5 + 500.0 * camera.scale,
            camera.y - camera.height * 0.5 + 500.0 * camera.scale,
        );
        let zoom = 1.7;
        let next_pan = pan_for_zoom_at(
            pan,
            1.0,
            zoom,
            (
                pointer.0 - camera.width * 0.5,
                pointer.1 - camera.height * 0.5,
            ),
        );
        let scale = camera.scale * zoom;
        let zoomed = Camera {
            scale,
            x: camera.width * 0.5 - 500.0 * scale + next_pan.0,
            y: camera.height * 0.5 - 500.0 * scale + next_pan.1,
            ..camera
        };
        let world_after = zoomed.world(pointer.0, pointer.1);
        assert!((world_before.x - world_after.x).abs() < 0.001);
        assert!((world_before.y - world_after.y).abs() < 0.001);
    }
}
