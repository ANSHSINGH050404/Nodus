//! The note graph and a deterministic force-directed layout.
//!
//! The graph is derived from resolved WikiLinks. It is a snapshot: rebuild it
//! after the link index changes. The interactive view keeps a deterministic,
//! settling simulation; the pure static layout remains available to callers.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::backlinks::{LinkIndex, LinkResolution};
use crate::notes::NoteId;

pub mod simulation;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphNode {
    pub note: NoteId,
    pub title: String,
    /// Number of distinct edges touching this node in this graph.
    pub degree: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphEdge {
    pub source: NoteId,
    pub target: NoteId,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl Graph {
    /// Build the global graph from the link index. Self-links and duplicate
    /// edges are omitted so the drawing stays readable.
    pub fn build(index: &LinkIndex) -> Self {
        let mut degree: BTreeMap<NoteId, usize> =
            index.notes().map(|note| (note.clone(), 0usize)).collect();
        let mut edges = BTreeSet::new();
        for source in index.notes() {
            for link in index.outgoing(source) {
                let LinkResolution::Note(target) = &link.resolution else {
                    continue;
                };
                if target == source {
                    continue;
                }
                let edge = GraphEdge {
                    source: source.clone(),
                    target: target.clone(),
                };
                // The graph is undirected: A -> B and B -> A are the same
                // connection for layout and display.
                let edge = if edge.source <= edge.target {
                    edge
                } else {
                    GraphEdge {
                        source: edge.target,
                        target: edge.source,
                    }
                };
                if edges.insert(edge) {
                    *degree.entry(source.clone()).or_default() += 1;
                    *degree.entry(target.clone()).or_default() += 1;
                }
            }
        }
        let mut nodes: Vec<GraphNode> = degree
            .into_iter()
            .map(|(note, degree)| GraphNode {
                title: note.title(),
                note,
                degree,
            })
            .collect();
        nodes.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.note.cmp(&b.note))
        });
        Self {
            nodes,
            edges: edges.into_iter().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn contains(&self, note: &NoteId) -> bool {
        self.nodes.iter().any(|node| &node.note == note)
    }

    pub fn node(&self, note: &NoteId) -> Option<&GraphNode> {
        self.nodes.iter().find(|node| &node.note == note)
    }

    pub fn neighbors(&self, note: &NoteId) -> Vec<&NoteId> {
        let mut neighbors = Vec::new();
        for edge in &self.edges {
            if &edge.source == note {
                neighbors.push(&edge.target);
            } else if &edge.target == note {
                neighbors.push(&edge.source);
            }
        }
        neighbors
    }

    /// The note and every note within `depth` hops, with the edges among them.
    pub fn local(&self, center: &NoteId, depth: usize) -> Self {
        if !self.contains(center) {
            return Self::default();
        }
        let adjacency = self.adjacency();
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        visited.insert(center.clone());
        queue.push_back((center.clone(), 0usize));
        while let Some((note, distance)) = queue.pop_front() {
            if distance >= depth {
                continue;
            }
            if let Some(neighbors) = adjacency.get(&note) {
                for neighbor in neighbors {
                    if visited.insert(neighbor.clone()) {
                        queue.push_back((neighbor.clone(), distance + 1));
                    }
                }
            }
        }
        let mut nodes = Vec::new();
        let mut degree: HashMap<NoteId, usize> =
            visited.iter().map(|note| (note.clone(), 0usize)).collect();
        let mut edges = Vec::new();
        for edge in &self.edges {
            if visited.contains(&edge.source) && visited.contains(&edge.target) {
                *degree.entry(edge.source.clone()).or_default() += 1;
                *degree.entry(edge.target.clone()).or_default() += 1;
                edges.push(edge.clone());
            }
        }
        for note in &visited {
            nodes.push(GraphNode {
                note: note.clone(),
                title: note.title(),
                degree: degree.get(note).copied().unwrap_or(0),
            });
        }
        nodes.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.note.cmp(&b.note))
        });
        edges.sort();
        Self { nodes, edges }
    }

    fn adjacency(&self) -> HashMap<NoteId, Vec<NoteId>> {
        let mut adjacency: HashMap<NoteId, Vec<NoteId>> = HashMap::new();
        for edge in &self.edges {
            adjacency
                .entry(edge.source.clone())
                .or_default()
                .push(edge.target.clone());
            adjacency
                .entry(edge.target.clone())
                .or_default()
                .push(edge.source.clone());
        }
        adjacency
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GraphLayout {
    pub positions: BTreeMap<NoteId, Point>,
}

impl GraphLayout {
    pub fn position(&self, note: &NoteId) -> Option<Point> {
        self.positions.get(note).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

/// Lay out `graph` in a `size × size` square.
///
/// Small and medium graphs use a deterministic Fruchterman–Reingold
/// simulation. Graphs larger than 400 nodes use a circle, because the O(n²)
/// repulsion pass stops being worth its cost; the global graph is meant for
/// orientation, not for reading every label at 10,000 notes.
pub fn layout(graph: &Graph, size: f32, iterations: u32) -> GraphLayout {
    let size = if size.is_finite() && size > 1.0 {
        size
    } else {
        1.0
    };
    if graph.nodes.is_empty() {
        return GraphLayout::default();
    }
    if graph.nodes.len() == 1 {
        let mut positions = BTreeMap::new();
        positions.insert(
            graph.nodes[0].note.clone(),
            Point::new(size / 2.0, size / 2.0),
        );
        return GraphLayout { positions };
    }
    let points = if graph.nodes.len() > 400 {
        circle_layout(graph.nodes.len(), size)
    } else {
        force_layout(graph, size, iterations.clamp(1, 600))
    };
    let positions = graph
        .nodes
        .iter()
        .zip(points)
        .map(|(node, point)| (node.note.clone(), point))
        .collect();
    GraphLayout { positions }
}

fn circle_layout(count: usize, size: f32) -> Vec<Point> {
    let center = size / 2.0;
    let radius = size * 0.4;
    (0..count)
        .map(|index| {
            let angle = std::f32::consts::TAU * index as f32 / count as f32;
            Point::new(center + radius * angle.cos(), center + radius * angle.sin())
        })
        .collect()
}

fn force_layout(graph: &Graph, size: f32, iterations: u32) -> Vec<Point> {
    let count = graph.nodes.len();
    let center = size / 2.0;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut points: Vec<Point> = (0..count)
        .map(|index| {
            let angle = std::f32::consts::TAU * index as f32 / count as f32;
            let radius = size * 0.32;
            let jitter = |rng: &mut Rng| (rng.next_f32() - 0.5) * size * 0.02;
            Point::new(
                center + radius * angle.cos() + jitter(&mut rng),
                center + radius * angle.sin() + jitter(&mut rng),
            )
        })
        .collect();

    let indices: HashMap<&NoteId, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (&node.note, index))
        .collect();
    let area = size * size;
    let k = (area / count as f32).sqrt();
    let mut temperature = size * 0.12;
    let margin = size * 0.04;
    let mut displacement = vec![Point::new(0.0, 0.0); count];

    for _ in 0..iterations {
        for value in displacement.iter_mut() {
            *value = Point::new(0.0, 0.0);
        }

        for i in 0..count {
            for j in (i + 1)..count {
                let dx = points[i].x - points[j].x;
                let dy = points[i].y - points[j].y;
                let distance = (dx * dx + dy * dy).sqrt().max(0.01);
                let force = k * k / distance;
                let ux = dx / distance;
                let uy = dy / distance;
                displacement[i].x += ux * force;
                displacement[i].y += uy * force;
                displacement[j].x -= ux * force;
                displacement[j].y -= uy * force;
            }
        }

        for edge in &graph.edges {
            let (Some(&source), Some(&target)) =
                (indices.get(&edge.source), indices.get(&edge.target))
            else {
                continue;
            };
            let dx = points[source].x - points[target].x;
            let dy = points[source].y - points[target].y;
            let distance = (dx * dx + dy * dy).sqrt().max(0.01);
            let force = distance * distance / k;
            let ux = dx / distance;
            let uy = dy / distance;
            displacement[source].x -= ux * force;
            displacement[source].y -= uy * force;
            displacement[target].x += ux * force;
            displacement[target].y += uy * force;
        }

        for (point, displacement) in points.iter_mut().zip(&displacement) {
            let dx = displacement.x + (center - point.x) * 1.8;
            let dy = displacement.y + (center - point.y) * 1.8;
            let length = (dx * dx + dy * dy).sqrt();
            if length > 0.0001 {
                let step = length.min(temperature);
                point.x += dx / length * step;
                point.y += dy / length * step;
            }
        }
        temperature *= 0.96;
    }
    let extent = points.iter().fold(1.0_f32, |extent, p| {
        extent.max((p.x - center).abs()).max((p.y - center).abs())
    });
    for point in &mut points {
        point.x = center + (point.x - center) * (center - margin) / extent;
        point.y = center + (point.y - center) * (center - margin) / extent;
    }
    points
}

struct Rng(u64);

impl Rng {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlinks::LinkIndex;

    fn note(path: &str) -> NoteId {
        NoteId::parse(path).unwrap()
    }

    fn index(notes: &[(&str, &str)]) -> LinkIndex {
        LinkIndex::build(
            notes
                .iter()
                .map(|(path, text)| (note(path), text.to_string())),
        )
    }

    fn sample() -> Graph {
        Graph::build(&index(&[
            ("A.md", "[[B]] [[C]]"),
            ("B.md", "[[C]]"),
            ("C.md", "[[A]]"),
            ("D.md", "no links"),
        ]))
    }

    #[test]
    fn build_dedupes_edges_and_skips_self_links() {
        let graph = Graph::build(&index(&[("A.md", "[[B]] [[B]] [[A]]"), ("B.md", "[[A]]")]));
        assert_eq!(graph.node_count(), 2);
        assert_eq!(graph.edge_count(), 1);
        assert_eq!(
            graph
                .nodes
                .iter()
                .find(|n| n.note == note("A.md"))
                .unwrap()
                .degree,
            1
        );
    }

    #[test]
    fn isolated_notes_are_nodes() {
        let graph = sample();
        assert_eq!(graph.node_count(), 4);
        assert_eq!(graph.edge_count(), 3);
        assert_eq!(graph.node(&note("D.md")).unwrap().degree, 0);
    }

    #[test]
    fn local_graph_is_a_ball() {
        let graph = sample();
        let local = graph.local(&note("A.md"), 1);
        let notes: BTreeSet<String> = local.nodes.iter().map(|n| n.note.to_string()).collect();
        assert_eq!(
            notes,
            BTreeSet::from(["A.md".to_string(), "B.md".to_string(), "C.md".to_string()])
        );
        assert_eq!(local.edge_count(), 3);
        assert!(graph.local(&note("Missing.md"), 1).is_empty());
    }

    #[test]
    fn layout_is_deterministic_and_bounded() {
        let graph = sample();
        let first = layout(&graph, 800.0, 120);
        let second = layout(&graph, 800.0, 120);
        assert_eq!(first.positions, second.positions);
        assert_eq!(first.positions.len(), 4);
        for point in first.positions.values() {
            assert!(point.x.is_finite() && point.y.is_finite());
            assert!((0.0..=800.0).contains(&point.x));
            assert!((0.0..=800.0).contains(&point.y));
        }
    }

    #[test]
    fn layout_handles_empty_and_single_node() {
        assert!(layout(&Graph::default(), 500.0, 50).is_empty());
        let single = Graph {
            nodes: vec![GraphNode {
                note: note("Only.md"),
                title: "Only".into(),
                degree: 0,
            }],
            edges: Vec::new(),
        };
        let result = layout(&single, 500.0, 50);
        assert_eq!(
            result.position(&note("Only.md")),
            Some(Point::new(250.0, 250.0))
        );
    }

    #[test]
    fn large_graphs_use_a_circle() {
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        for index in 0..450 {
            nodes.push(GraphNode {
                note: note(&format!("N{index}.md")),
                title: format!("N{index}"),
                degree: 1,
            });
        }
        for index in 0..449 {
            edges.push(GraphEdge {
                source: note(&format!("N{index}.md")),
                target: note(&format!("N{}.md", index + 1)),
            });
        }
        let graph = Graph { nodes, edges };
        let result = layout(&graph, 1000.0, 50);
        assert_eq!(result.positions.len(), 450);
        for point in result.positions.values() {
            let distance = ((point.x - 500.0).powi(2) + (point.y - 500.0).powi(2)).sqrt();
            assert!((distance - 400.0).abs() < 0.01);
        }
    }
}
