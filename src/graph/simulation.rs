use std::collections::{BTreeMap, BTreeSet};

use super::{Graph, Point};
use crate::notes::NoteId;

const CENTER: Point = Point::new(500.0, 500.0);
const MIN_ALPHA: f32 = 0.002;
/// Peak drift offset, in world units, is the amplitude the view passes in.
/// This is the slowest the drift may become before it counts as stopped.
const DRIFT_MIN_WEIGHT: f32 = 0.002;
/// How quickly drift fades in and out when a note is dragged, pinned, or
/// motion is toggled. Fast enough to feel deliberate, slow enough to avoid a
/// visible jump.
const DRIFT_RAMP: f32 = 5.0;
/// Pointer repulsion reach and strength, in world units. Only small graphs use
/// it; a 500-note field of dodging dots is noise.
const CURSOR_RADIUS: f32 = 150.0;
const CURSOR_PUSH: f32 = 26.0;

#[derive(Clone, Debug)]
struct Particle {
    position: Point,
    velocity: Point,
    /// Deterministic per-note phase so no two notes drift in lockstep.
    phase: f32,
    /// World-space drift offset, already scaled by `drift_weight`.
    drift: Point,
    /// Eased 0..=1 multiplier; 0 for pinned or dragged notes.
    drift_weight: f32,
    /// Eased pointer repulsion offset in world units.
    cursor: Point,
}

#[derive(Clone, Debug)]
pub struct GraphSimulation {
    particles: BTreeMap<NoteId, Particle>,
    edges: BTreeSet<(NoteId, NoteId)>,
    dragged: Option<(NoteId, Point)>,
    pinned: BTreeSet<NoteId>,
    cursor: Option<Point>,
    alpha: f32,
    /// Presentation clock for drift. Deterministic per session; it is not
    /// persisted because drift is decoration, not layout.
    time: f32,
    motion: bool,
}

impl Default for GraphSimulation {
    fn default() -> Self {
        Self {
            particles: BTreeMap::new(),
            edges: BTreeSet::new(),
            dragged: None,
            pinned: BTreeSet::new(),
            cursor: None,
            alpha: 0.0,
            time: 0.0,
            motion: true,
        }
    }
}

/// What the view needs to know after a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionState {
    /// The force layout is still settling and wants full-rate frames.
    pub layout_settling: bool,
    /// Drift is easing to a halt because motion was just turned off.
    pub paused_drift: bool,
}

impl MotionState {
    /// Whether the view must keep painting at the display rate. Idle drift is
    /// driven by a slower timer instead, so it is deliberately not included.
    pub fn needs_frames(self) -> bool {
        self.layout_settling || self.paused_drift
    }
}

impl GraphSimulation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reconcile(&mut self, graph: &Graph) {
        let notes: BTreeSet<_> = graph.nodes.iter().map(|node| node.note.clone()).collect();
        let edges: BTreeSet<_> = graph
            .edges
            .iter()
            .filter(|edge| notes.contains(&edge.source) && notes.contains(&edge.target))
            .map(|edge| {
                if edge.source < edge.target {
                    (edge.source.clone(), edge.target.clone())
                } else {
                    (edge.target.clone(), edge.source.clone())
                }
            })
            .filter(|(source, target)| source != target)
            .collect();
        let changed = self.edges != edges || self.particles.keys().ne(notes.iter());
        self.particles.retain(|note, _| notes.contains(note));
        self.pinned.retain(|note| notes.contains(note));
        let existing: BTreeMap<_, _> = self
            .particles
            .iter()
            .map(|(note, particle)| (note.clone(), particle.position))
            .collect();
        let seeds = component_seeds(&notes, &edges);
        for (index, note) in notes.iter().enumerate() {
            if self.particles.contains_key(note) {
                continue;
            }
            let angle = index as f32 * 2.399_963_1;
            let mut position = seeds.get(note).copied().unwrap_or(CENTER);
            let neighbors: Vec<_> = edges
                .iter()
                .filter_map(|(source, target)| {
                    let neighbor = if source == note {
                        target
                    } else if target == note {
                        source
                    } else {
                        return None;
                    };
                    existing.get(neighbor).copied()
                })
                .collect();
            if !neighbors.is_empty() {
                let count = neighbors.len() as f32;
                position = Point::new(
                    neighbors.iter().map(|p| p.x).sum::<f32>() / count + 90.0 * angle.cos(),
                    neighbors.iter().map(|p| p.y).sum::<f32>() / count + 90.0 * angle.sin(),
                );
            }
            self.particles.insert(
                note.clone(),
                Particle {
                    position,
                    velocity: Point::new(0.0, 0.0),
                    phase: note_phase(note),
                    drift: Point::new(0.0, 0.0),
                    drift_weight: 0.0,
                    cursor: Point::new(0.0, 0.0),
                },
            );
        }
        self.edges = edges;
        if self
            .dragged
            .as_ref()
            .is_some_and(|(note, _)| !notes.contains(note))
        {
            self.dragged = None;
        }
        if changed {
            self.wake();
        }
    }

    /// The settled layout position plus the current presentation drift.
    pub fn position(&self, note: &NoteId) -> Option<Point> {
        self.particles.get(note).map(|particle| {
            Point::new(
                particle.position.x + particle.drift.x + particle.cursor.x,
                particle.position.y + particle.drift.y + particle.cursor.y,
            )
        })
    }

    /// Stops force integration and drift for this note, so an arrangement a
    /// user made by dragging stays where they put it.
    pub fn pin(&mut self, note: &NoteId) {
        if self.particles.contains_key(note) {
            self.pinned.insert(note.clone());
        }
    }

    pub fn is_pinned(&self, note: &NoteId) -> bool {
        self.pinned.contains(note)
    }

    /// Turning motion off fades the drift out without moving the layout.
    pub fn set_motion(&mut self, motion: bool) {
        self.motion = motion;
    }

    /// Lets nearby notes lean away from the pointer. Pass None when the
    /// pointer leaves, so the graph settles back into its layout.
    pub fn set_cursor(&mut self, cursor: Option<Point>) {
        self.cursor = cursor.filter(|point| point.x.is_finite() && point.y.is_finite());
    }

    pub fn set_dragged(&mut self, dragged: Option<(NoteId, Point)>) {
        let dragged = dragged.filter(|(note, point)| {
            self.particles.contains_key(note) && point.x.is_finite() && point.y.is_finite()
        });
        if self.dragged == dragged {
            return;
        }
        if let Some((note, position)) = &dragged {
            if let Some(particle) = self.particles.get_mut(note) {
                particle.position = *position;
                particle.velocity = Point::new(0.0, 0.0);
                particle.drift = Point::new(0.0, 0.0);
                particle.drift_weight = 0.0;
            }
            // Only a live drag reheats the layout. Releasing a note must not
            // start a fresh settle, or the graph would drift back around the
            // pin the user just placed.
            self.wake();
        }
        self.dragged = dragged;
    }

    pub fn wake(&mut self) {
        self.alpha = if self.particles.is_empty() { 0.0 } else { 1.0 };
    }

    pub fn is_settled(&self) -> bool {
        self.alpha == 0.0
    }

    /// Advances the force layout and the presentation drift.
    ///
    /// `drift_amplitude` is the peak offset in world units. The view passes a
    /// screen-space size divided by the camera scale, so the drift reads the
    /// same at every zoom level. Long gaps are bounded so waking the app
    /// cannot throw particles across the graph.
    pub fn step(&mut self, dt_seconds: f32, drift_amplitude: f32) -> MotionState {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return MotionState {
                layout_settling: !self.is_settled(),
                paused_drift: self.paused_drift(),
            };
        }
        let dt = dt_seconds.min(1.0 / 15.0);
        self.time += dt;
        if !self.is_settled() {
            let steps = (dt / (1.0 / 120.0)).ceil() as usize;
            for _ in 0..steps {
                self.integrate(dt / steps as f32);
            }
            self.alpha *= (-1.8 * dt).exp();
            if self.alpha < MIN_ALPHA {
                self.alpha = 0.0;
                for particle in self.particles.values_mut() {
                    particle.velocity = Point::new(0.0, 0.0);
                }
            }
        }
        self.update_drift(dt, drift_amplitude);
        MotionState {
            layout_settling: !self.is_settled(),
            paused_drift: self.paused_drift(),
        }
    }

    fn update_drift(&mut self, dt: f32, amplitude: f32) {
        let amplitude = if amplitude.is_finite() {
            amplitude.max(0.0)
        } else {
            0.0
        };
        let ramp = 1.0 - (-DRIFT_RAMP * dt).exp();
        let time = self.time;
        let dragged = self.dragged.as_ref().map(|(note, _)| note);
        let cursor = self.cursor;
        for (note, particle) in self.particles.iter_mut() {
            let free = self.motion && !self.pinned.contains(note) && dragged != Some(note);
            let target = if free { 1.0 } else { 0.0 };
            particle.drift_weight += (target - particle.drift_weight) * ramp;
            if target == 0.0 && particle.drift_weight < DRIFT_MIN_WEIGHT {
                particle.drift_weight = 0.0;
            }
            particle.drift = drift_point(particle.phase, time, amplitude * particle.drift_weight);
            let push = match cursor {
                Some(cursor) if free => {
                    let dx = particle.position.x - cursor.x;
                    let dy = particle.position.y - cursor.y;
                    let distance = dx.hypot(dy).max(0.01);
                    if distance < CURSOR_RADIUS {
                        let strength = (1.0 - distance / CURSOR_RADIUS).powi(2) * CURSOR_PUSH;
                        Point::new(dx / distance * strength, dy / distance * strength)
                    } else {
                        Point::new(0.0, 0.0)
                    }
                }
                _ => Point::new(0.0, 0.0),
            };
            particle.cursor.x += (push.x - particle.cursor.x) * ramp;
            particle.cursor.y += (push.y - particle.cursor.y) * ramp;
        }
    }

    fn paused_drift(&self) -> bool {
        !self.motion
            && self.particles.values().any(|particle| {
                particle.drift_weight > DRIFT_MIN_WEIGHT
                    || particle.cursor.x.abs() > 0.01
                    || particle.cursor.y.abs() > 0.01
            })
    }

    fn integrate(&mut self, dt: f32) {
        let ids: Vec<_> = self.particles.keys().collect();
        let indices: BTreeMap<_, _> = ids.iter().enumerate().map(|(i, note)| (*note, i)).collect();
        let mut particles: Vec<_> = self.particles.values().cloned().collect();
        let mut forces = vec![Point::new(0.0, 0.0); particles.len()];
        for i in 0..particles.len() {
            for j in (i + 1)..particles.len() {
                let mut dx = particles[j].position.x - particles[i].position.x;
                let mut dy = particles[j].position.y - particles[i].position.y;
                let mut distance = dx.hypot(dy);
                if distance < 0.01 {
                    let angle = (i + j * 17) as f32 * 2.399_963_1;
                    dx = angle.cos();
                    dy = angle.sin();
                    distance = 1.0;
                }
                let magnitude =
                    160_000.0 / distance.max(24.0).powi(2) + (32.0 - distance).max(0.0) * 25.0;
                let x = dx / distance * magnitude;
                let y = dy / distance * magnitude;
                forces[i].x -= x;
                forces[i].y -= y;
                forces[j].x += x;
                forces[j].y += y;
            }
        }
        for (source, target) in &self.edges {
            let (Some(&i), Some(&j)) = (indices.get(source), indices.get(target)) else {
                continue;
            };
            let dx = particles[j].position.x - particles[i].position.x;
            let dy = particles[j].position.y - particles[i].position.y;
            let distance = dx.hypot(dy).max(0.01);
            let magnitude = (distance - 90.0) * 2.5;
            let x = dx / distance * magnitude;
            let y = dy / distance * magnitude;
            forces[i].x += x;
            forces[i].y += y;
            forces[j].x -= x;
            forces[j].y -= y;
        }
        for (index, particle) in particles.iter_mut().enumerate() {
            if self
                .dragged
                .as_ref()
                .is_some_and(|(note, _)| note == ids[index])
                || self.pinned.contains(ids[index])
            {
                continue;
            }
            let force = &forces[index];
            let damping = (-5.0 * dt).exp();
            particle.velocity.x = (particle.velocity.x
                + (force.x + (CENTER.x - particle.position.x) * 0.15) * self.alpha * dt)
                * damping;
            particle.velocity.y = (particle.velocity.y
                + (force.y + (CENTER.y - particle.position.y) * 0.15) * self.alpha * dt)
                * damping;
            let speed = particle.velocity.x.hypot(particle.velocity.y);
            if speed > 500.0 {
                particle.velocity.x *= 500.0 / speed;
                particle.velocity.y *= 500.0 / speed;
            }
            particle.position.x += particle.velocity.x * dt;
            particle.position.y += particle.velocity.y * dt;
            if !particle.position.x.is_finite() || !particle.position.y.is_finite() {
                particle.position = CENTER;
                particle.velocity = Point::new(0.0, 0.0);
            }
        }
        for (destination, particle) in self.particles.values_mut().zip(particles) {
            *destination = particle;
        }
    }
}

/// A stable phase per note. FNV-1a keeps it identical across sessions,
/// platforms and note order, which is what lets positions stay recognisable.
pub fn note_phase(note: &NoteId) -> f32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in note.as_path().to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 10_000) as f32 / 10_000.0 * std::f32::consts::TAU
}

/// Two out-of-step sinusoids per axis. The result is bounded by
/// `1.42 * amplitude`, so drift can never wander away from the layout.
fn drift_point(phase: f32, time: f32, amplitude: f32) -> Point {
    let x = (time * 0.31 + phase).sin() + (time * 0.19 + phase * 1.7).sin() * 0.42;
    let y = (time * 0.27 + phase * 2.3).cos() + (time * 0.13 + phase).cos() * 0.38;
    Point::new(x * amplitude, y * amplitude)
}

fn component_seeds(
    notes: &BTreeSet<NoteId>,
    edges: &BTreeSet<(NoteId, NoteId)>,
) -> BTreeMap<NoteId, Point> {
    let mut adjacency: BTreeMap<&NoteId, Vec<&NoteId>> = BTreeMap::new();
    for (source, target) in edges {
        adjacency.entry(source).or_default().push(target);
        adjacency.entry(target).or_default().push(source);
    }
    let mut remaining = notes.clone();
    let mut groups = Vec::new();
    while let Some(start) = remaining.pop_first() {
        let mut group = vec![start.clone()];
        let mut stack = vec![start];
        while let Some(note) = stack.pop() {
            if let Some(neighbors) = adjacency.get(&note) {
                for neighbor in neighbors {
                    if remaining.remove(*neighbor) {
                        group.push((*neighbor).clone());
                        stack.push((*neighbor).clone());
                    }
                }
            }
        }
        group.sort_by(|a, b| {
            adjacency
                .get(b)
                .map_or(0, Vec::len)
                .cmp(&adjacency.get(a).map_or(0, Vec::len))
                .then_with(|| a.cmp(b))
        });
        groups.push(group);
    }
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a[0].cmp(&b[0])));
    let connected = groups.iter().filter(|group| group.len() > 1).count();
    let max_radius = groups
        .iter()
        .filter(|group| group.len() > 1)
        .map(|group| ((group.len() - 1) as f32 * 90.0 / std::f32::consts::TAU).max(100.0))
        .fold(0.0_f32, f32::max);
    let orbit = if connected > 1 {
        ((max_radius * 2.0 + 80.0) * connected as f32 / std::f32::consts::TAU).max(240.0)
    } else {
        0.0
    };
    let isolate_count = groups.len() - connected;
    let isolate_orbit = if connected > 0 {
        orbit + max_radius + 120.0
    } else {
        (isolate_count as f32 * 72.0 / std::f32::consts::TAU).max(100.0)
    };
    let mut positions = BTreeMap::new();
    for (index, group) in groups.iter().enumerate() {
        if group.len() == 1 {
            // Equal-radius seeds preserve a hollow ring under the symmetric
            // forces. A sunflower distribution fills the available area while
            // keeping placement deterministic and independent of frame timing.
            let isolated_index = (index - connected) as f32;
            let angle = isolated_index * 2.399_963_1;
            let radius =
                isolate_orbit * ((isolated_index + 0.5) / isolate_count.max(1) as f32).sqrt();
            let point = if groups.len() == 1 {
                CENTER
            } else {
                Point::new(
                    CENTER.x + radius * angle.cos(),
                    CENTER.y + radius * angle.sin(),
                )
            };
            positions.insert(group[0].clone(), point);
            continue;
        }
        let angle = index as f32 * std::f32::consts::TAU / connected as f32;
        let center = Point::new(
            CENTER.x + orbit * angle.cos(),
            CENTER.y + orbit * angle.sin(),
        );
        positions.insert(group[0].clone(), center);
        let radius = ((group.len() - 1) as f32 * 90.0 / std::f32::consts::TAU).max(100.0);
        for (member, note) in group.iter().skip(1).enumerate() {
            let angle = member as f32 * std::f32::consts::TAU / (group.len() - 1) as f32;
            positions.insert(
                note.clone(),
                Point::new(
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                ),
            );
        }
    }
    positions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{GraphEdge, GraphNode};

    fn graph(count: usize) -> Graph {
        let notes: Vec<_> = (0..count)
            .map(|i| NoteId::parse(format!("{i}.md")).unwrap())
            .collect();
        Graph {
            nodes: notes
                .iter()
                .map(|note| GraphNode {
                    note: note.clone(),
                    title: note.title(),
                    degree: 0,
                })
                .collect(),
            edges: notes
                .windows(2)
                .map(|pair| GraphEdge {
                    source: pair[0].clone(),
                    target: pair[1].clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn isolated_notes_do_not_form_a_hollow_ring() {
        let mut fixture = graph(73);
        fixture.edges.clear();
        for group in 0..2 {
            for member in 1..16 {
                fixture.edges.push(GraphEdge {
                    source: fixture.nodes[group * 16].note.clone(),
                    target: fixture.nodes[group * 16 + member].note.clone(),
                });
            }
        }
        for member in 1..8 {
            fixture.edges.push(GraphEdge {
                source: fixture.nodes[member].note.clone(),
                target: fixture.nodes[member + 1].note.clone(),
            });
        }
        assert_eq!(fixture.edges.len(), 37);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&fixture);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let radii: Vec<_> = fixture.nodes[32..]
            .iter()
            .map(|node| {
                let point = simulation.position(&node.note).unwrap();
                (point.x - CENTER.x).hypot(point.y - CENTER.y)
            })
            .collect();
        let min = radii.iter().copied().fold(f32::MAX, f32::min);
        let max = radii.iter().copied().fold(0.0_f32, f32::max);
        assert!(
            max - min > max * 0.35,
            "isolated notes must occupy an area, not a perimeter: min={min:.1}, max={max:.1}"
        );
    }

    #[test]
    fn deterministic_finite_and_stops_requesting_frames() {
        let graph = graph(80);
        let mut a = GraphSimulation::new();
        let mut b = GraphSimulation::new();
        a.reconcile(&graph);
        b.reconcile(&graph);
        for _ in 0..600 {
            a.step(1.0 / 60.0, 0.0);
            b.step(1.0 / 60.0, 0.0);
        }
        assert!(a.is_settled());
        assert!(!a.step(1.0 / 60.0, 0.0).needs_frames());
        for node in &graph.nodes {
            let position = a.position(&node.note).unwrap();
            assert!(position.x.is_finite() && position.y.is_finite());
            assert_eq!(Some(position), b.position(&node.note));
        }
    }

    #[test]
    fn independent_groups_remain_separated_after_settling() {
        let mut graph = graph(0);
        let mut groups = Vec::new();
        for group in 0..7 {
            let notes: Vec<_> = (0..8)
                .map(|member| NoteId::parse(format!("group{group}/note{member}.md")).unwrap())
                .collect();
            for note in &notes {
                graph.nodes.push(GraphNode {
                    note: note.clone(),
                    title: note.title(),
                    degree: 0,
                });
            }
            for member in 0..8 {
                graph.edges.push(GraphEdge {
                    source: notes[member].clone(),
                    target: notes[(member + 1) % 8].clone(),
                });
                if member > 0 {
                    graph.edges.push(GraphEdge {
                        source: notes[0].clone(),
                        target: notes[member].clone(),
                    });
                }
            }
            groups.push(notes);
        }
        for index in 0..17 {
            let note = NoteId::parse(format!("isolated{index}.md")).unwrap();
            graph.nodes.push(GraphNode {
                title: note.title(),
                note,
                degree: 0,
            });
        }
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let centers: Vec<_> = groups
            .iter()
            .map(|group| {
                let points: Vec<_> = group
                    .iter()
                    .map(|note| simulation.position(note).unwrap())
                    .collect();
                Point::new(
                    points.iter().map(|p| p.x).sum::<f32>() / points.len() as f32,
                    points.iter().map(|p| p.y).sum::<f32>() / points.len() as f32,
                )
            })
            .collect();
        let mut min_centroid = f32::MAX;
        for (index, a) in centers.iter().enumerate() {
            for b in centers.iter().skip(index + 1) {
                min_centroid = min_centroid.min((a.x - b.x).hypot(a.y - b.y));
            }
        }
        let average_nearest = groups
            .iter()
            .flat_map(|group| {
                group.iter().map(|note| {
                    let a = simulation.position(note).unwrap();
                    group
                        .iter()
                        .filter(|other| *other != note)
                        .map(|other| {
                            let b = simulation.position(other).unwrap();
                            (a.x - b.x).hypot(a.y - b.y)
                        })
                        .fold(f32::MAX, f32::min)
                })
            })
            .sum::<f32>()
            / 56.0;
        eprintln!(
            "73-note fixture: minimum cluster centroid distance={min_centroid:.1}, mean nearest in-cluster spacing={average_nearest:.1}"
        );
        assert!(
            min_centroid > 150.0,
            "independent components should not merge visually"
        );
        assert!(
            average_nearest > 60.0,
            "connected nodes need readable separation"
        );
        assert!(simulation.is_settled());
    }

    #[test]
    fn drag_pins_note_and_pulls_connected_neighbor() {
        let graph = graph(2);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let neighbor = &graph.nodes[1].note;
        let before = simulation.position(neighbor).unwrap();
        let anchor = Point::new(900.0, 500.0);
        simulation.set_dragged(Some((graph.nodes[0].note.clone(), anchor)));
        for _ in 0..120 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        assert_eq!(simulation.position(&graph.nodes[0].note), Some(anchor));
        assert!(simulation.position(neighbor).unwrap().x > before.x + 20.0);
        simulation.set_dragged(None);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        assert!(simulation.is_settled());
    }

    #[test]
    fn releasing_a_drag_does_not_restart_the_layout() {
        let graph = graph(4);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        assert!(simulation.is_settled());
        let note = graph.nodes[0].note.clone();
        simulation.set_dragged(Some((note.clone(), Point::new(700.0, 400.0))));
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        assert!(
            simulation.is_settled(),
            "a held drag settles like any layout"
        );
        simulation.set_dragged(None);
        simulation.pin(&note);
        assert!(
            !simulation.step(1.0 / 60.0, 0.0).needs_frames(),
            "dropping a note must not reheat the layout"
        );
    }

    #[test]
    fn reconcile_retains_existing_positions_and_does_not_wake_on_reorder() {
        let mut graph = graph(3);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let before = simulation.position(&graph.nodes[0].note);
        graph.nodes.reverse();
        simulation.reconcile(&graph);
        assert!(simulation.is_settled());
        graph.nodes.push(GraphNode {
            note: NoteId::parse("new.md").unwrap(),
            title: "new".into(),
            degree: 0,
        });
        simulation.reconcile(&graph);
        assert_eq!(before, simulation.position(&graph.nodes[2].note));
        assert!(!simulation.is_settled());
        graph.nodes.remove(0);
        simulation.reconcile(&graph);
        assert_eq!(simulation.particles.len(), graph.nodes.len());
        simulation.reconcile(&Graph {
            nodes: Vec::new(),
            edges: Vec::new(),
        });
        assert!(simulation.is_settled());
    }
    #[test]
    fn drift_is_bounded_deterministic_and_never_changes_the_layout() {
        let graph = graph(40);
        let mut a = GraphSimulation::new();
        let mut b = GraphSimulation::new();
        a.set_motion(false);
        b.set_motion(false);
        a.reconcile(&graph);
        b.reconcile(&graph);
        for _ in 0..600 {
            a.step(1.0 / 60.0, 10.0);
            b.step(1.0 / 60.0, 10.0);
        }
        let settled: Vec<_> = graph
            .nodes
            .iter()
            .map(|node| a.position(&node.note).unwrap())
            .collect();
        a.set_motion(true);
        b.set_motion(true);
        for _ in 0..600 {
            a.step(1.0 / 60.0, 10.0);
            b.step(1.0 / 60.0, 10.0);
        }
        let mut moved = false;
        for (node, base) in graph.nodes.iter().zip(&settled) {
            let position = a.position(&node.note).unwrap();
            assert_eq!(Some(position), b.position(&node.note));
            // Two sinusoids per axis: the sum can never exceed 1.42 amplitudes.
            assert!((position.x - base.x).abs() <= 15.0);
            assert!((position.y - base.y).abs() <= 15.0);
            moved |= (position.x - base.x).abs() + (position.y - base.y).abs() > 1.0;
        }
        assert!(moved, "settled notes must keep drifting");
    }

    #[test]
    fn the_pointer_pushes_nearby_notes_and_lets_them_return() {
        let graph = graph(3);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let note = graph.nodes[0].note.clone();
        let anchor = simulation.position(&note).unwrap();
        simulation.set_cursor(Some(Point::new(anchor.x + 8.0, anchor.y)));
        for _ in 0..90 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let pushed = simulation.position(&note).unwrap();
        assert!(
            pushed.x < anchor.x - 1.0,
            "a note near the pointer must lean away: before={anchor:?} after={pushed:?}"
        );
        simulation.set_cursor(None);
        for _ in 0..240 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let relaxed = simulation.position(&note).unwrap();
        assert!(
            (relaxed.x - anchor.x).abs() < 1.0 && (relaxed.y - anchor.y).abs() < 1.0,
            "the note must return once the pointer leaves: {relaxed:?}"
        );
    }

    #[test]
    fn pinning_stops_drift_and_layout_for_a_dragged_note() {
        let graph = graph(6);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 0.0);
        }
        let note = graph.nodes[0].note.clone();
        let placed = Point::new(700.0, 420.0);
        simulation.set_dragged(Some((note.clone(), placed)));
        simulation.step(1.0 / 60.0, 10.0);
        simulation.set_dragged(None);
        simulation.pin(&note);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 10.0);
        }
        assert!(simulation.is_pinned(&note));
        assert_eq!(simulation.position(&note), Some(placed));
    }

    #[test]
    fn turning_motion_off_returns_notes_to_their_layout_and_stops_frames() {
        let graph = graph(12);
        let mut simulation = GraphSimulation::new();
        simulation.reconcile(&graph);
        for _ in 0..600 {
            simulation.step(1.0 / 60.0, 10.0);
        }
        simulation.set_motion(false);
        let mut frames = 0;
        loop {
            let state = simulation.step(1.0 / 60.0, 10.0);
            frames += 1;
            if !state.needs_frames() {
                break;
            }
            assert!(frames < 600, "drift must stop ramping down");
        }
        assert!(frames > 1, "drift must ramp out instead of jumping");
        let settled: Vec<_> = graph
            .nodes
            .iter()
            .map(|node| simulation.position(&node.note).unwrap())
            .collect();
        for _ in 0..60 {
            assert!(!simulation.step(1.0 / 60.0, 10.0).needs_frames());
        }
        for (node, expected) in graph.nodes.iter().zip(settled) {
            assert_eq!(simulation.position(&node.note), Some(expected));
        }
    }
}
