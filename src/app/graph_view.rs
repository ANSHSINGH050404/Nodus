use super::*;
use crate::graph::Point as GraphPoint;
use gpui::{BorderStyle, Corners, Edges, Hsla, quad};

/// Full index replacements can share the same revision. Generation separates
/// workspace loads and refreshes, while revision tracks incremental edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GraphRequest {
    generation: u64,
    revision: u64,
    local: Option<(Option<NoteId>, usize)>,
}

impl GraphRequest {
    fn build(&self, index: &NoteIndex) -> (Graph, usize) {
        let graph = Graph::build(index.links());
        let mut graph = match &self.local {
            None => graph,
            Some((Some(center), depth)) => graph.local(center, *depth),
            Some((None, _)) => Graph::default(),
        };
        let total = graph.nodes.len();
        // A dense local graph can exceed the node cap. Graph::local sorts by
        // title, so the focused note can sort last; keeping it first stops the
        // cap from removing it and every edge that touches it.
        if let Some((Some(center), _)) = &self.local {
            graph.nodes.sort_by_key(|node| node.note != *center);
        }
        graph.nodes.truncate(500);
        let visible: HashSet<_> = graph.nodes.iter().map(|node| &node.note).collect();
        graph
            .edges
            .retain(|edge| visible.contains(&edge.source) && visible.contains(&edge.target));
        (graph, total)
    }
}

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
        if let Some(sound) = &self.graph_sound {
            sound.open_tone();
        }
        self.graph_hovered = None;
        self.graph_open = false;
        self.open_note(note, true, window, cx);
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

    fn graph_node_radius(degree: usize, zoom: f32) -> f32 {
        let base = if degree == 0 {
            2.4
        } else {
            (3.5 + (degree as f32).sqrt() * 1.2).min(10.0)
        };
        base * zoom.sqrt().clamp(0.7, 1.6)
    }

    /// The note whose neighbourhood is lit: the pointer wins, then keyboard
    /// selection, then the note the user is reading.
    fn graph_traced(&self) -> Option<NoteId> {
        if let Some(note) = &self.graph_hovered {
            return Some(note.clone());
        }
        if let Some(note) = &self.graph_selected {
            return Some(note.clone());
        }
        let active = self.active_note()?;
        self.graph_cache
            .as_ref()
            .filter(|graph| graph.contains(active))
            .map(|_| active.clone())
    }

    fn graph_node_at(&self, position: gpui::Point<gpui::Pixels>) -> Option<NoteId> {
        let graph = self.graph_cache.as_ref()?;
        let origin = self.graph_viewport.get().origin;
        let x = f32::from(position.x - origin.x);
        let y = f32::from(position.y - origin.y);
        let camera = self.graph_camera();
        let mut best: Option<(f32, NoteId)> = None;
        for node in &graph.nodes {
            let Some(point) = self.graph_simulation.position(&node.note) else {
                continue;
            };
            let (nx, ny) = camera.screen(point);
            let radius = Self::graph_node_radius(node.degree, self.graph_camera_zoom) + 5.0;
            let distance = (nx - x).powi(2) + (ny - y).powi(2);
            if distance <= radius * radius
                && best.as_ref().is_none_or(|(closest, _)| distance < *closest)
            {
                best = Some((distance, node.note.clone()));
            }
        }
        best.map(|(_, note)| note)
    }

    /// Plays the traced note's pentatonic voice. Audio failures stay silent by
    /// design: sound is presentation and must never block the graph.
    fn graph_pluck(&mut self, note: &NoteId, screen_x: f32) {
        if !self.graph_sound_enabled {
            return;
        }
        if self.graph_sound.is_none() {
            let mut sound = crate::audio::GraphSound::new();
            if let Some(sound) = sound.as_mut() {
                sound.set_enabled(true);
            }
            self.graph_sound = sound;
        }
        let Some(sound) = &self.graph_sound else {
            return;
        };
        let now = Instant::now();
        if self
            .graph_sound_at
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(55))
        {
            return;
        }
        self.graph_sound_at = Some(now);
        let pitch =
            (crate::graph::simulation::note_phase(note) / std::f32::consts::TAU * 5.0) as u8;
        let width = f32::from(self.graph_viewport.get().size.width).max(1.0);
        let pan = (screen_x / width * 2.0 - 1.0).clamp(-1.0, 1.0);
        sound.pluck(pitch, pan);
    }

    pub(super) fn set_graph_motion(&mut self, motion: bool, cx: &mut Context<Self>) {
        if self.graph_motion == motion && self.graph_motion_override == Some(motion) {
            return;
        }
        self.graph_motion = motion;
        self.graph_motion_override = Some(motion);
        self.graph_simulation.set_motion(motion);
        self.graph_last_tick = Instant::now();
        self.persist_graph_preferences(cx);
        cx.notify();
    }

    pub(super) fn set_graph_sound(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if enabled {
            if self.graph_sound.is_none() {
                self.graph_sound = crate::audio::GraphSound::new();
            }
            let Some(sound) = self.graph_sound.as_mut() else {
                self.push_toast(
                    ToastKind::Error,
                    "No audio output is available for graph sound.",
                    cx,
                );
                return;
            };
            sound.set_enabled(true);
            sound.toggle_tone();
        } else {
            // Dropping the stream stops anything still ringing; the next
            // enable builds a fresh one, so a stopped sink is never reused.
            self.graph_sound = None;
        }
        self.graph_sound_enabled = enabled;
        self.persist_graph_preferences(cx);
        cx.notify();
    }

    pub(super) fn persist_graph_preferences(&mut self, cx: &mut Context<Self>) {
        let result = {
            let mut persisted = self.persisted.lock().unwrap();
            persisted.graph_motion = self.graph_motion_override;
            persisted.graph_sound = self.graph_sound_enabled;
            persisted.save()
        };
        if let Err(error) = result {
            self.push_toast(
                ToastKind::Error,
                format!("Could not save graph preferences. {error}"),
                cx,
            );
        }
    }

    /// The graph drifts for as long as motion is on, so idle repaints are paced
    /// by a timer instead of the display's frame clock.
    fn ensure_graph_drift_driver(&mut self, cx: &mut Context<Self>) {
        if self.graph_drift_driver {
            return;
        }
        self.graph_drift_driver = true;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let keep = weak
                    .update(cx, |this, cx| {
                        if !this.graph_open || !this.graph_motion || !this.graph_window_active {
                            this.graph_drift_driver = false;
                            return false;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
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
            GraphGesture::Idle => {
                let hovered = self.graph_node_at(event.position);
                if hovered != self.graph_hovered {
                    self.graph_hovered = hovered;
                    if let Some(note) = self.graph_hovered.clone() {
                        let x = self
                            .graph_simulation
                            .position(&note)
                            .map(|point| self.graph_camera().screen(point).0)
                            .unwrap_or(0.0);
                        self.graph_pluck(&note, x);
                    }
                    cx.notify();
                }
            }
        }
    }

    fn graph_release(&mut self, cx: &mut Context<Self>) {
        match self.graph_gesture.clone() {
            GraphGesture::DraggingNode { note, .. } => {
                self.graph_simulation.set_dragged(None);
                // A note the user placed stays where they put it, so the next
                // force pass cannot pull it away again.
                self.graph_simulation.pin(&note);
            }
            _ => self.graph_simulation.set_dragged(None),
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

    fn graph_request(&self) -> Option<GraphRequest> {
        let runtime = self.runtime.as_ref()?;
        self.graph_open.then(|| GraphRequest {
            generation: self.graph_generation,
            revision: runtime.index.links_revision(),
            local: self
                .graph_local
                .then(|| (self.active_note().cloned(), self.graph_depth.clamp(1, 3))),
        })
    }

    fn schedule_graph(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.graph_request() else {
            return;
        };
        if self.graph_cache.is_some() && self.graph_cache_key.as_ref() == Some(&request) {
            return;
        }
        // No hit testing against stale nodes. Coalesce repeated invalidations
        // into the next render rather than queueing more index snapshots.
        self.graph_cache = None;
        self.graph_hovered = None;
        if self.graph_building {
            return;
        }
        let Some(runtime) = &self.runtime else { return };
        let index = runtime.index.clone();
        self.graph_building = true;
        cx.spawn(async move |weak, cx| {
            let (request, graph, total) = cx
                .background_executor()
                .spawn(async move {
                    let (graph, total) = request.build(&index);
                    (request, graph, total)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.graph_building = false;
                if this.graph_request().as_ref() == Some(&request) {
                    this.graph_simulation.reconcile(&graph);
                    this.graph_label_slots.clear();
                    this.graph_heat.clear();
                    if this
                        .graph_selected
                        .as_ref()
                        .is_some_and(|note| !graph.contains(note))
                    {
                        this.graph_selected = None;
                    }
                    this.graph_cache = Some(graph);
                    this.graph_cache_key = Some(request);
                    this.graph_total_nodes = total;
                }
                if this.graph_open {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn render_graph_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.schedule_graph(cx);
        let loading = self.graph_cache.is_none();
        let now = Instant::now();
        let elapsed = now
            .duration_since(self.graph_last_tick)
            .as_secs_f32()
            .clamp(0.0, 0.05);
        self.graph_last_tick = now;
        self.graph_time += elapsed;
        self.graph_window_active = window.is_window_active();

        // The amplitude stays constant: the simulation fades drift in and out
        // itself, so toggling motion never makes notes jump.
        let zoom_before = self.graph_camera();
        let drift = 3.0 / zoom_before.scale.max(0.05);
        let motion = if !loading && window.is_window_active() {
            self.graph_simulation.step(elapsed, drift)
        } else {
            crate::graph::simulation::MotionState::default()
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
        if window.is_window_active() && self.graph_motion {
            self.ensure_graph_drift_driver(cx);
        }

        let camera = self.graph_camera();
        let theme = self.theme;
        let empty = Graph::default();
        let graph = self.graph_cache.as_ref().unwrap_or(&empty);
        let hover_active = self.graph_hovered.is_some();
        let traced = self.graph_traced();
        let neighbors: HashSet<NoteId> = traced
            .as_ref()
            .map(|note| graph.neighbors(note).into_iter().cloned().collect())
            .unwrap_or_default();
        let heat_ease = 1.0 - (-14.0 * elapsed).exp();

        let mut painted = Vec::with_capacity(graph.nodes.len());
        let mut label_candidates = Vec::new();
        let mut node_obstacles = Vec::new();
        let mut heat_animating = false;
        for (index, node) in graph.nodes.iter().enumerate() {
            let Some(position) = self.graph_simulation.position(&node.note) else {
                continue;
            };
            let (x, y) = camera.screen(position);
            let radius = Self::graph_node_radius(node.degree, self.graph_camera_zoom);
            let hot = traced.as_ref() == Some(&node.note);
            let related = neighbors.contains(&node.note);
            // Motion off also cools the trace, so a still graph is a still
            // graph rather than a pulse of leftover colour.
            let target = if !self.graph_motion {
                0.0
            } else if hot {
                1.0
            } else if related {
                0.45
            } else {
                0.0
            };
            let heat = self.graph_heat.entry(node.note.clone()).or_insert(0.0);
            *heat += (target - *heat) * heat_ease;
            if (target - *heat).abs() < 0.01 {
                *heat = target;
            } else {
                heat_animating = true;
            }
            let heat = *heat;
            let mut color = if node.degree == 0 {
                theme.muted.opacity(0.32)
            } else {
                theme.fg.opacity(0.62)
            };
            if hover_active && !hot && heat < 0.06 {
                color = color.opacity(0.38);
            }
            node_obstacles.push((
                x - radius - 2.0,
                y - radius - 2.0,
                radius * 2.0 + 4.0,
                radius * 2.0 + 4.0,
            ));
            painted.push(PaintedNode {
                x,
                y,
                radius,
                color,
                heat,
                traced: hot,
            });
            let priority = if hot {
                0
            } else if self.graph_selected.as_ref() == Some(&node.note) {
                1
            } else if related {
                2
            } else {
                3
            };
            label_candidates.push((priority, usize::MAX - node.degree, index, x, y, radius));
        }

        if window.is_window_active() && (motion.needs_frames() || camera_moving || heat_animating) {
            window.request_animation_frame();
        }

        let mut edge_segments = Vec::with_capacity(graph.edges.len());
        for edge in &graph.edges {
            let (Some(a), Some(b)) = (
                self.graph_simulation.position(&edge.source),
                self.graph_simulation.position(&edge.target),
            ) else {
                continue;
            };
            let (ax, ay) = camera.screen(a);
            let (bx, by) = camera.screen(b);
            let hot = traced
                .as_ref()
                .is_some_and(|note| note == &edge.source || note == &edge.target);
            let length = (bx - ax).hypot(by - ay);
            let curve =
                edge_curvature(&edge.source, &edge.target) * (length * 0.09).clamp(3.0, 26.0);
            edge_segments.push((ax, ay, bx, by, curve, hot));
        }

        // Dust only sits behind local graphs; the global view stays legible.
        let dust = if self.graph_local
            && self.graph_motion
            && graph.nodes.len() <= 220
            && self.graph_camera_zoom < 2.4
        {
            (0..64u32)
                .map(|index| {
                    let x = hash_unit(index, 7) * (camera.width + 240.0) - 120.0
                        + self.graph_camera_pan.0 * 0.06
                        + (self.graph_time * 0.5 + hash_unit(index, 4) * 30.0).sin() * 8.0;
                    let y = hash_unit(index, 13) * (camera.height + 240.0) - 120.0
                        + self.graph_camera_pan.1 * 0.06
                        + (self.graph_time * 0.7 + hash_unit(index, 5) * 30.0).sin() * 6.0;
                    (x, y)
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        label_candidates.sort_by_key(|candidate| (candidate.0, candidate.1, candidate.2));
        let mut occupied: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut title_counts = HashMap::new();
        for node in &graph.nodes {
            *title_counts.entry(node.title.as_str()).or_insert(0usize) += 1;
        }
        let overview = self.graph_camera_zoom < 1.6;
        let label_budget = ((camera.width * camera.height / 50_000.0) as usize).clamp(6, 18);
        let mut overview_labels = 0;
        let mut overlays: Vec<AnyElement> = Vec::new();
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
            };
            let Some((lx, ly)) = placement.place_sticky(
                &mut self.graph_label_slots,
                &node.note,
                camera,
                &occupied,
                &node_obstacles,
            ) else {
                continue;
            };
            if priority == 3 {
                overview_labels += 1;
            }
            occupied.push((lx - 3.0, ly - 2.0, width + 6.0, 22.0));
            overlays.push(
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
                        theme.muted.opacity(if hover_active && priority > 2 {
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

        let readout: Option<(String, String, usize)> = traced.as_ref().and_then(|note| {
            graph.node(note).map(|node| {
                (
                    node.title.clone(),
                    note.as_path().display().to_string(),
                    node.degree,
                )
            })
        });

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
                    .child(div().text_xs().text_color(theme.muted).child(if loading {
                        "Loading".to_string()
                    } else if self.graph_total_nodes > graph.nodes.len() {
                        format!(
                            "{} of {} notes · {} links",
                            graph.nodes.len(),
                            self.graph_total_nodes,
                            graph.edges.len()
                        )
                    } else {
                        format!("{} notes · {} links", graph.nodes.len(), graph.edges.len())
                    })),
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
                                        window.focus(&this.graph_focus);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                compact_button("graph-global", "Global", !self.graph_local)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.graph_local = false;
                                        window.focus(&this.graph_focus);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        compact_button("graph-motion", "Motion", self.graph_motion).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.set_graph_motion(!this.graph_motion, cx)
                            }),
                        ),
                    )
                    .child(
                        compact_button(
                            "graph-system-motion",
                            "System motion",
                            self.graph_motion_override.is_none(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.follow_system_motion(cx))),
                    )
                    .child(
                        compact_button("graph-sound", "Sound", self.graph_sound_enabled).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.set_graph_sound(!this.graph_sound_enabled, cx)
                            }),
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
        let cold_edge = theme.muted.opacity(if hover_active { 0.10 } else { 0.26 });
        let hot_edge = theme.accent.opacity(0.62);
        let accent = theme.accent;
        let dust_color = theme.muted.opacity(0.12);
        let canvas_element = div()
            .id("graph-canvas")
            .key_context("NodusGraph")
            .track_focus(&self.graph_focus)
            .tab_index(0)
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(theme.bg)
            .cursor(if self.graph_hovered.is_some() {
                gpui::CursorStyle::PointingHand
            } else if matches!(self.graph_gesture, GraphGesture::Idle) {
                gpui::CursorStyle::OpenHand
            } else {
                gpui::CursorStyle::ClosedHand
            })
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => {
                        if let Some(note) = this.graph_selected.clone()
                            && this
                                .graph_cache
                                .as_ref()
                                .is_some_and(|graph| graph.contains(&note))
                        {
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
                                let note = graph.nodes[index].note.clone();
                                let x = this
                                    .graph_simulation
                                    .position(&note)
                                    .map(|point| this.graph_camera().screen(point).0)
                                    .unwrap_or(0.0);
                                this.graph_selected = Some(note.clone());
                                this.graph_pluck(&note, x);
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
                    match this.graph_node_at(event.position) {
                        Some(note) => {
                            this.graph_selected = Some(note.clone());
                            this.graph_suppress_click = false;
                            this.graph_gesture = GraphGesture::PressedNode {
                                note,
                                origin: event.position,
                            };
                        }
                        None => {
                            this.graph_selected = None;
                            this.graph_gesture = GraphGesture::Panning {
                                last: event.position,
                            };
                        }
                    }
                    window.focus(&this.graph_focus);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(
                |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() >= 2
                        && !this.graph_suppress_click
                        && let Some(note) = this.graph_selected.clone()
                        && this
                            .graph_cache
                            .as_ref()
                            .is_some_and(|graph| graph.contains(&note))
                    {
                        this.open_graph_note(note, window, cx);
                    }
                },
            ))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.graph_pointer_move(event, cx)))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered && this.graph_hovered.is_some() {
                    this.graph_hovered = None;
                    cx.notify();
                }
            }))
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
                    move |frame, window, _| {
                        if viewport.replace(frame) != frame {
                            window.request_animation_frame();
                        }
                    },
                    move |frame, _, window, _| {
                        let ox = frame.origin.x;
                        let oy = frame.origin.y;
                        for (x, y) in &dust {
                            window.paint_quad(quad(
                                bounds(
                                    point(ox + px(*x - 1.2), oy + px(*y - 1.2)),
                                    size(px(2.4), px(2.4)),
                                ),
                                Corners::all(px(1.2)),
                                dust_color,
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                        let mut cold = PathBuilder::stroke(px(1.0));
                        let mut hot = PathBuilder::stroke(px(1.4));
                        let mut has_cold = false;
                        let mut has_hot = false;
                        for (ax, ay, bx, by, curve, is_hot) in &edge_segments {
                            let dx = bx - ax;
                            let dy = by - ay;
                            let length = dx.hypot(dy).max(1.0);
                            let control = point(
                                ox + px((ax + bx) * 0.5 - dy / length * curve),
                                oy + px((ay + by) * 0.5 + dx / length * curve),
                            );
                            let builder = if *is_hot { &mut hot } else { &mut cold };
                            builder.move_to(point(ox + px(*ax), oy + px(*ay)));
                            builder.curve_to(point(ox + px(*bx), oy + px(*by)), control);
                            if *is_hot {
                                has_hot = true;
                            } else {
                                has_cold = true;
                            }
                        }
                        if has_cold
                            && let Ok(path) = cold.build()
                        {
                            window.paint_path(path, cold_edge);
                        }
                        if has_hot
                            && let Ok(path) = hot.build()
                        {
                            window.paint_path(path, hot_edge);
                        }
                        for node in &painted {
                            if node.traced {
                                let ring = node.radius + 4.0;
                                window.paint_quad(quad(
                                    bounds(
                                        point(ox + px(node.x - ring), oy + px(node.y - ring)),
                                        size(px(ring * 2.0), px(ring * 2.0)),
                                    ),
                                    Corners::all(px(ring)),
                                    accent.opacity(0.20),
                                    Edges::all(px(0.0)),
                                    gpui::transparent_black(),
                                    BorderStyle::Solid,
                                ));
                            }
                            let area = bounds(
                                point(
                                    ox + px(node.x - node.radius),
                                    oy + px(node.y - node.radius),
                                ),
                                size(px(node.radius * 2.0), px(node.radius * 2.0)),
                            );
                            window.paint_quad(quad(
                                area,
                                Corners::all(px(node.radius)),
                                node.color,
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                            if node.heat > 0.01 {
                                window.paint_quad(quad(
                                    area,
                                    Corners::all(px(node.radius)),
                                    accent.opacity(node.heat),
                                    Edges::all(px(0.0)),
                                    gpui::transparent_black(),
                                    BorderStyle::Solid,
                                ));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(overlays)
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
                        .child(if loading {
                            "Building graph..."
                        } else {
                            "No notes in this graph. Choose Global or add a linked note."
                        }),
                )
            })
            .child(div()
                .absolute()
                .bottom(px(10.0))
                .left(px(14.0))
                .max_w(px((camera.width - 28.0).max(140.0)))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .text_xs()
                .child(match readout {
                    Some((title, path, degree)) => div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(div().text_color(theme.fg).truncate().child(title))
                        .child(
                            div()
                                .text_color(theme.muted)
                                .truncate()
                                .child(format!("{path} · {degree} links")),
                        )
                        .into_any_element(),
                    None => div()
                        .text_color(theme.muted)
                        .child(
                            "Drag notes to arrange · Scroll to zoom · Double-click or Enter to open",
                        )
                        .into_any_element(),
                }));

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(canvas_element)
    }
}

/// One node flattened into screen space for the canvas pass.
struct PaintedNode {
    x: f32,
    y: f32,
    radius: f32,
    color: Hsla,
    heat: f32,
    traced: bool,
}

#[derive(Clone, Copy)]
struct LabelPlacement {
    x: f32,
    y: f32,
    radius: f32,
    width: f32,
    focused: bool,
}

impl LabelPlacement {
    fn candidates(&self) -> [(f32, f32); 4] {
        let Self {
            x,
            y,
            radius,
            width,
            ..
        } = self;
        [
            (x + radius + 6.0, y - 9.0),
            (x - radius - 6.0 - width, y - 9.0),
            (x - width * 0.5, y + radius + 5.0),
            (x - width * 0.5, y - radius - 23.0),
        ]
    }

    fn fits(
        &self,
        lx: f32,
        ly: f32,
        camera: Camera,
        occupied: &[(f32, f32, f32, f32)],
        nodes: &[(f32, f32, f32, f32)],
    ) -> bool {
        let rect = (lx, ly, self.width, 18.0);
        lx >= 8.0
            && ly >= 8.0
            && lx + self.width <= camera.width - 8.0
            && ly + 18.0 <= camera.height - 8.0
            && !occupied.iter().any(|other| overlaps(rect, *other))
            && !nodes.iter().any(|other| overlaps(rect, *other))
    }

    fn fallback(&self, camera: Camera) -> Option<(f32, f32)> {
        self.focused.then_some((
            (self.x + self.radius + 6.0).clamp(8.0, (camera.width - self.width - 8.0).max(8.0)),
            self.y.clamp(8.0, camera.height - 26.0),
        ))
    }

    /// Picks a slot by trying the note's previous slot first. Keeping the slot
    /// stable stops drifting nodes from making labels flip and flicker.
    fn place_sticky(
        &self,
        slots: &mut HashMap<NoteId, usize>,
        note: &NoteId,
        camera: Camera,
        occupied: &[(f32, f32, f32, f32)],
        nodes: &[(f32, f32, f32, f32)],
    ) -> Option<(f32, f32)> {
        let candidates = self.candidates();
        if let Some(&slot) = slots.get(note)
            && slot < candidates.len()
            && self.fits(
                candidates[slot].0,
                candidates[slot].1,
                camera,
                occupied,
                nodes,
            )
        {
            return Some(candidates[slot]);
        }
        for (slot, candidate) in candidates.iter().enumerate() {
            if self.fits(candidate.0, candidate.1, camera, occupied, nodes) {
                slots.insert(note.clone(), slot);
                return Some(*candidate);
            }
        }
        self.fallback(camera)
    }

    #[cfg(test)]
    fn place(
        &self,
        camera: Camera,
        occupied: &[(f32, f32, f32, f32)],
        nodes: &[(f32, f32, f32, f32)],
    ) -> Option<(f32, f32)> {
        self.candidates()
            .into_iter()
            .find(|&(lx, ly)| self.fits(lx, ly, camera, occupied, nodes))
            .or_else(|| self.fallback(camera))
    }
}

fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// A deterministic 0..=1 value per (index, salt) pair. Used for dust, which
/// must not jitter between frames.
fn hash_unit(index: u32, salt: u32) -> f32 {
    let mut hash = index
        .wrapping_mul(374_761_393)
        .wrapping_add(salt.wrapping_mul(668_265_263));
    hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
    ((hash ^ (hash >> 16)) & 0x00FF_FFFF) as f32 / 16_777_216.0
}

/// Which way an edge bows, fixed per pair so the curve never flickers.
fn edge_curvature(source: &NoteId, target: &NoteId) -> f32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source
        .as_path()
        .to_string_lossy()
        .bytes()
        .chain(target.as_path().to_string_lossy().bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash & 1 == 0 { 1.0 } else { -1.0 }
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
    fn local_build_caps_edges_and_distinguishes_replaced_indexes_and_depth() {
        let center = NoteId::parse("Z.md").unwrap();
        let mut notes = Vec::new();
        let mut links = String::new();
        for i in 0..510 {
            let title = format!("A{i}");
            links.push_str(&format!("[[{title}]] "));
            notes.push((NoteId::parse(format!("{title}.md")).unwrap(), String::new()));
        }
        notes.push((center.clone(), links));
        let index = NoteIndex::build(notes);
        let request = GraphRequest {
            generation: 1,
            revision: index.links_revision(),
            local: Some((Some(center.clone()), 1)),
        };
        let (graph, total) = request.build(&index);
        assert_eq!(total, 511);
        assert_eq!(graph.node_count(), 500);
        assert_eq!(graph.edge_count(), 499);
        assert_eq!(graph.nodes[0].note, center);
        assert_ne!(
            request,
            GraphRequest {
                generation: 2,
                ..request.clone()
            }
        );
        assert_ne!(
            request,
            GraphRequest {
                local: Some((Some(center), 2)),
                ..request.clone()
            }
        );
        assert_ne!(
            request,
            GraphRequest {
                local: None,
                ..request.clone()
            }
        );
    }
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
