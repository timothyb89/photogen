//! Dividing an image into pieces that follow its edges, and giving the
//! pieces labels that agree with their neighbours.
//!
//! Choosing something per pixel (which ramp a relief column is built from,
//! say) on color alone gives ragged, blotchy regions wherever two choices
//! are nearly as good. Two steps fix that. The image is first cut into small
//! pieces whose borders follow its edges, so that any region built from them
//! has natural outlines. The pieces are then labelled together, trading how
//! well each label suits each piece against the length of border between
//! differently labelled pieces, with an optimizer that can move whole areas
//! at once.

use std::collections::BTreeMap;

use crate::color::{Lab, dist2};
use crate::plan::neighbours;

/// An image cut into connected pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Pieces {
    pub width: usize,
    pub height: usize,
    /// Piece index of every pixel.
    pub piece_of: Vec<u32>,
    pub count: usize,
}

/// Rounds of moving piece centres to the middle of their pixels.
const REFINEMENTS: usize = 8;

/// Pieces smaller than this fraction of the size asked for are merged into
/// a neighbour.
const SMALLEST_PIECE: f32 = 0.25;

/// Scale from Oklab distance to the units of [`crate::color::delta_e`].
const DELTA_E: f32 = 100.0;

/// Cuts an image into pieces of about `piece_px` pixels whose borders follow
/// its edges (the SLIC method). `compactness` is the color difference, as
/// [`crate::color::delta_e`], that counts as much as lying a whole piece's
/// width away: higher gives squarer pieces, lower lets them follow color
/// more freely.
pub fn superpixels(colors: &[Lab], width: usize, height: usize, piece_px: usize, compactness: f32) -> Pieces {
    assert_eq!(colors.len(), width * height, "colors do not match dimensions");
    let step = (piece_px.max(1) as f32).sqrt();
    if step < 1.5 || colors.is_empty() {
        return Pieces { width, height, piece_of: (0..colors.len() as u32).collect(), count: colors.len() };
    }

    // Centres start on a grid and are refined toward the mean color and
    // position of the pixels nearest to them, in color and space together.
    let (columns, rows) = ((width as f32 / step).ceil() as usize, (height as f32 / step).ceil() as usize);
    let mut centres: Vec<([f32; 3], [f32; 2])> = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = ((column as f32 + 0.5) * step, (row as f32 + 0.5) * step);
            let (px, py) = ((x as usize).min(width - 1), (y as usize).min(height - 1));
            centres.push((colors[py * width + px], [x, y]));
        }
    }
    let spatial = (compactness / DELTA_E / step).powi(2);
    let reach = (1.5 * step).ceil() as isize;
    let mut nearest = vec![u32::MAX; colors.len()];
    let mut distance = vec![f32::INFINITY; colors.len()];
    for _ in 0..REFINEMENTS {
        distance.fill(f32::INFINITY);
        for (k, &(color, [cx, cy])) in centres.iter().enumerate() {
            let (x0, y0) = (cx as isize, cy as isize);
            for y in (y0 - reach).max(0)..=(y0 + reach).min(height as isize - 1) {
                for x in (x0 - reach).max(0)..=(x0 + reach).min(width as isize - 1) {
                    let p = y as usize * width + x as usize;
                    let offset = (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2);
                    let d = dist2(colors[p], color) + spatial * offset;
                    if d < distance[p] {
                        distance[p] = d;
                        nearest[p] = k as u32;
                    }
                }
            }
        }
        let mut sums = vec![([0.0f64; 5], 0u32); centres.len()];
        for (p, &k) in nearest.iter().enumerate().filter(|(_, k)| **k != u32::MAX) {
            let (sum, n) = &mut sums[k as usize];
            let values = [colors[p][0], colors[p][1], colors[p][2], (p % width) as f32 + 0.5, (p / width) as f32 + 0.5];
            for (s, v) in sum.iter_mut().zip(values) {
                *s += f64::from(v);
            }
            *n += 1;
        }
        for (centre, (sum, n)) in centres.iter_mut().zip(sums) {
            if n > 0 {
                let mean = sum.map(|v| (v / f64::from(n)) as f32);
                *centre = ([mean[0], mean[1], mean[2]], [mean[3], mean[4]]);
            }
        }
    }

    // Pixels claimed by one centre need not be connected. Split them into
    // connected pieces, then fold the fragments into neighbours.
    let mut piece_of = vec![u32::MAX; colors.len()];
    let mut stats: Vec<([f64; 3], usize)> = Vec::new();
    let mut pending = Vec::new();
    for start in 0..colors.len() {
        if piece_of[start] != u32::MAX {
            continue;
        }
        let piece = stats.len() as u32;
        let mut stat = ([0.0f64; 3], 0usize);
        piece_of[start] = piece;
        pending.push(start);
        while let Some(p) = pending.pop() {
            for (s, v) in stat.0.iter_mut().zip(colors[p]) {
                *s += f64::from(v);
            }
            stat.1 += 1;
            for n in neighbours(p, width, height) {
                if piece_of[n] == u32::MAX && nearest[n] == nearest[start] {
                    piece_of[n] = piece;
                    pending.push(n);
                }
            }
        }
        stats.push(stat);
    }
    let mut parent: Vec<u32> = (0..stats.len() as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let smallest = (piece_px as f32 * SMALLEST_PIECE).ceil() as usize;
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); stats.len()];
    for (p, &piece) in piece_of.iter().enumerate() {
        if stats[piece as usize].1 < smallest {
            members[piece as usize].push(p as u32);
        }
    }
    let mean = |stat: &([f64; 3], usize)| -> Lab { stat.0.map(|v| (v / stat.1 as f64) as f32) };
    for piece in 0..stats.len() as u32 {
        let own = root(&mut parent, piece);
        if members[piece as usize].is_empty() || stats[own as usize].1 >= smallest {
            continue;
        }
        let mut best: Option<(u32, f32)> = None;
        for &p in &members[piece as usize] {
            for n in neighbours(p as usize, width, height) {
                let other = root(&mut parent, piece_of[n]);
                if other != own {
                    let d = dist2(mean(&stats[own as usize]), mean(&stats[other as usize]));
                    if best.is_none_or(|(_, least)| d < least) {
                        best = Some((other, d));
                    }
                }
            }
        }
        if let Some((other, _)) = best {
            parent[own as usize] = other;
            let (sum, n) = stats[own as usize];
            for (s, v) in stats[other as usize].0.iter_mut().zip(sum) {
                *s += v;
            }
            stats[other as usize].1 += n;
        }
    }
    let mut renumbered = vec![u32::MAX; stats.len()];
    let mut count = 0;
    for piece in &mut piece_of {
        let r = root(&mut parent, *piece) as usize;
        if renumbered[r] == u32::MAX {
            renumbered[r] = count;
            count += 1;
        }
        *piece = renumbered[r];
    }
    Pieces { width, height, piece_of, count: count as usize }
}

impl Pieces {
    /// Every pair of touching pieces with the length of their shared border
    /// in pixel edges, in a fixed order.
    pub fn borders(&self) -> Vec<(u32, u32, u32)> {
        let mut borders: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for p in 0..self.piece_of.len() {
            let a = self.piece_of[p];
            let (right, below) = (p + 1, p + self.width);
            for n in [(right % self.width != 0).then_some(right), (below < self.piece_of.len()).then_some(below)] {
                let Some(b) = n.map(|n| self.piece_of[n]) else { continue };
                if a != b {
                    *borders.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
        }
        borders.into_iter().map(|((a, b), length)| (a, b, length)).collect()
    }
}

/// A flow network for minimum cuts (Dinic's algorithm).
struct Network {
    /// Edges leaving each node; edge `e` and `e ^ 1` are a pair in opposite
    /// directions.
    leaving: Vec<Vec<u32>>,
    to: Vec<u32>,
    capacity: Vec<f64>,
}

const FLOW_EPSILON: f64 = 1e-9;

impl Network {
    fn new(nodes: usize) -> Self {
        Self { leaving: vec![Vec::new(); nodes], to: Vec::new(), capacity: Vec::new() }
    }

    fn connect(&mut self, from: usize, to: usize, forward: f64, backward: f64) {
        for (a, b, capacity) in [(from, to, forward), (to, from, backward)] {
            self.leaving[a].push(self.to.len() as u32);
            self.to.push(b as u32);
            self.capacity.push(capacity);
        }
    }

    /// Saturates the network from `source` to `sink` and returns which nodes
    /// are still reachable from the source: its side of a minimum cut.
    fn source_side(&mut self, source: usize, sink: usize) -> Vec<bool> {
        let nodes = self.leaving.len();
        let mut level = vec![u32::MAX; nodes];
        let mut queue = Vec::with_capacity(nodes);
        loop {
            // Distances from the source along edges with room left.
            level.fill(u32::MAX);
            level[source] = 0;
            queue.clear();
            queue.push(source);
            let mut head = 0;
            while head < queue.len() {
                let u = queue[head];
                head += 1;
                for &e in &self.leaving[u] {
                    let v = self.to[e as usize] as usize;
                    if level[v] == u32::MAX && self.capacity[e as usize] > FLOW_EPSILON {
                        level[v] = level[u] + 1;
                        queue.push(v);
                    }
                }
            }
            if level[sink] == u32::MAX {
                return level.iter().map(|&l| l != u32::MAX).collect();
            }
            // Push flow along shortest paths until none is left.
            let mut next = vec![0usize; nodes];
            let mut path: Vec<u32> = Vec::new();
            let mut u = source;
            loop {
                if u == sink {
                    let room = path.iter().map(|&e| self.capacity[e as usize]).fold(f64::INFINITY, f64::min);
                    for &e in &path {
                        self.capacity[e as usize] -= room;
                        self.capacity[e as usize ^ 1] += room;
                    }
                    path.clear();
                    u = source;
                    continue;
                }
                let onward = self.leaving[u][next[u]..].iter().position(|&e| {
                    let v = self.to[e as usize] as usize;
                    self.capacity[e as usize] > FLOW_EPSILON && level[v] == level[u] + 1
                });
                match onward {
                    Some(skip) => {
                        next[u] += skip;
                        let e = self.leaving[u][next[u]];
                        path.push(e);
                        u = self.to[e as usize] as usize;
                    }
                    None => {
                        // A dead end: never come back this round.
                        level[u] = u32::MAX;
                        let Some(e) = path.pop() else { break };
                        u = self.to[e as usize ^ 1] as usize;
                    }
                }
            }
        }
    }
}

/// Rounds of offering every label to every node before settling.
const MAX_ROUNDS: usize = 6;

/// Labels the nodes of a graph to minimize the sum of each node's cost for
/// its label plus the weight of every edge whose ends are labelled
/// differently.
///
/// `cost` holds `labels` values per node. `edges` are `(node, node, weight)`.
/// The search starts from `start` if given, otherwise from each node's own
/// cheapest label. The method (alpha-expansion) offers one label at a time
/// to all nodes at once and finds, by a minimum cut, the best set of nodes
/// to take it, so whole areas change hands in one move where node-by-node
/// improvement would stay stuck.
pub fn label_graph(cost: &[f32], labels: usize, edges: &[(u32, u32, f32)], start: Option<&[u8]>) -> Vec<u8> {
    assert!(labels > 0 && labels <= usize::from(u8::MAX) + 1 && cost.len().is_multiple_of(labels));
    let nodes = cost.len() / labels;
    let at = |node: usize, label: u8| f64::from(cost[node * labels + usize::from(label)]);
    let mut chosen: Vec<u8> = match start {
        Some(start) => {
            assert!(start.len() == nodes && start.iter().all(|&l| usize::from(l) < labels), "start does not fit");
            start.to_vec()
        }
        None => (0..nodes)
            .map(|n| (0..labels as u8).min_by(|&a, &b| at(n, a).total_cmp(&at(n, b))).unwrap_or(0))
            .collect(),
    };
    if labels < 2 || edges.is_empty() {
        return chosen;
    }
    let energy = |chosen: &[u8]| -> f64 {
        let own: f64 = (0..nodes).map(|n| at(n, chosen[n])).sum();
        let cut: f64 =
            edges.iter().filter(|e| chosen[e.0 as usize] != chosen[e.1 as usize]).map(|e| f64::from(e.2)).sum();
        own + cut
    };
    let mut least = energy(&chosen);
    for _ in 0..MAX_ROUNDS {
        let mut improved = false;
        for offered in 0..labels as u8 {
            // Each node either keeps its label (source side) or takes the
            // offered one (sink side).
            let (source, sink) = (nodes, nodes + 1);
            let mut keep: Vec<f64> = (0..nodes).map(|n| at(n, chosen[n])).collect();
            let mut take: Vec<f64> =
                (0..nodes).map(|n| if chosen[n] == offered { at(n, chosen[n]) } else { at(n, offered) }).collect();
            let mut network = Network::new(nodes + 2);
            for &(a, b, weight) in edges {
                let (a, b, weight) = (a as usize, b as usize, f64::from(weight));
                let differs = |x: u8, y: u8| if x == y { 0.0 } else { weight };
                // The edge's cost for (keep, keep), (keep, take), (take, keep).
                let both_keep = differs(chosen[a], chosen[b]);
                let b_takes = differs(chosen[a], offered);
                let a_takes = differs(offered, chosen[b]);
                take[a] += a_takes - both_keep;
                take[b] -= a_takes;
                network.connect(a, b, b_takes + a_takes - both_keep, 0.0);
            }
            for n in 0..nodes {
                let floor = keep[n].min(take[n]);
                keep[n] -= floor;
                take[n] -= floor;
                network.connect(source, n, take[n], 0.0);
                network.connect(n, sink, keep[n], 0.0);
            }
            let keeps = network.source_side(source, sink);
            let proposal: Vec<u8> = (0..nodes).map(|n| if keeps[n] { chosen[n] } else { offered }).collect();
            let proposed = energy(&proposal);
            if proposed < least - 1e-6 * least.abs().max(1.0) {
                chosen = proposal;
                least = proposed;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(l: f32) -> Lab {
        [l, 0.0, 0.0]
    }

    #[test]
    fn pieces_are_connected_cover_the_image_and_follow_an_edge() {
        // Dark left of a slanted edge, light right of it.
        let (width, height) = (40, 30);
        let colors: Vec<Lab> = (0..width * height).map(|p| gray(if p % width + p / width / 3 < 18 { 0.2 } else { 0.8 })).collect();
        let pieces = superpixels(&colors, width, height, 36, 10.0);
        assert!(pieces.count >= 20 && pieces.count <= 60, "{} pieces", pieces.count);
        assert!(pieces.piece_of.iter().all(|&k| (k as usize) < pieces.count));
        // No piece straddles the edge.
        let mut seen: Vec<Option<bool>> = vec![None; pieces.count];
        for (p, &k) in pieces.piece_of.iter().enumerate() {
            let light = colors[p][0] > 0.5;
            assert_eq!(*seen[k as usize].get_or_insert(light), light, "piece {k} straddles the edge");
        }
        // Every piece is one connected area.
        let mut reached = vec![false; colors.len()];
        let mut found = 0;
        for start in 0..colors.len() {
            if reached[start] {
                continue;
            }
            found += 1;
            let mut pending = vec![start];
            reached[start] = true;
            while let Some(p) = pending.pop() {
                for n in neighbours(p, width, height) {
                    if !reached[n] && pieces.piece_of[n] == pieces.piece_of[start] {
                        reached[n] = true;
                        pending.push(n);
                    }
                }
            }
        }
        assert_eq!(found, pieces.count);
    }

    #[test]
    fn one_pixel_pieces_when_asked_and_borders_are_counted() {
        let colors = vec![gray(0.5); 6];
        let pieces = superpixels(&colors, 3, 2, 1, 10.0);
        assert_eq!(pieces.piece_of, [0, 1, 2, 3, 4, 5]);
        assert_eq!(pieces.borders().len(), 7);
        let halves = Pieces { width: 4, height: 2, piece_of: vec![0, 0, 1, 1, 0, 0, 0, 1], count: 2 };
        assert_eq!(halves.borders(), [(0, 1, 3)]);
    }

    #[test]
    fn minimum_cut_separates_source_from_sink_at_the_narrowest_point() {
        // source -3-> a -1-> b -3-> sink: the middle edge is the cut.
        let mut network = Network::new(4);
        network.connect(0, 1, 3.0, 0.0);
        network.connect(1, 2, 1.0, 0.0);
        network.connect(2, 3, 3.0, 0.0);
        assert_eq!(network.source_side(0, 3), [true, true, false, false]);
    }

    /// The best labelling of a small graph by trying every one.
    fn exhaustive(cost: &[f32], labels: usize, edges: &[(u32, u32, f32)]) -> f64 {
        let nodes = cost.len() / labels;
        let mut least = f64::INFINITY;
        for code in 0..labels.pow(nodes as u32) {
            let label = |n: usize| code / labels.pow(n as u32) % labels;
            let own: f64 = (0..nodes).map(|n| f64::from(cost[n * labels + label(n)])).sum();
            let cut: f64 =
                edges.iter().filter(|e| label(e.0 as usize) != label(e.1 as usize)).map(|e| f64::from(e.2)).sum();
            least = least.min(own + cut);
        }
        least
    }

    #[test]
    fn labelling_moves_a_whole_area_that_single_moves_cannot() {
        // A chain of six nodes. The middle four slightly prefer label 1, the
        // ends strongly prefer 0, and borders are costly: all should take 0,
        // which no single node gains by doing alone once its neighbours
        // disagree.
        let cost = [0.0, 9.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 9.0];
        let edges: Vec<(u32, u32, f32)> = (0..5).map(|i| (i, i + 1, 3.0)).collect();
        assert_eq!(label_graph(&cost, 2, &edges, None), [0; 6]);
        // Nor does a poor starting point hold it back.
        assert_eq!(label_graph(&cost, 2, &edges, Some(&[1; 6])), [0; 6]);
        // With cheap borders each node goes its own way.
        let cheap: Vec<(u32, u32, f32)> = (0..5).map(|i| (i, i + 1, 0.1)).collect();
        assert_eq!(label_graph(&cost, 2, &cheap, None), [0, 1, 1, 1, 1, 0]);
    }

    #[test]
    fn labelling_is_close_to_the_best_possible_on_small_graphs() {
        // Pseudo-random costs on a 3 x 3 grid with three labels.
        let noise = |i: usize| ((i as f32 * 12.9898).sin() * 43758.547).fract().abs();
        let (labels, nodes) = (3, 9);
        let cost: Vec<f32> = (0..nodes * labels).map(|i| 4.0 * noise(i)).collect();
        let mut edges = Vec::new();
        for n in 0..nodes as u32 {
            if n % 3 != 2 {
                edges.push((n, n + 1, 1.0 + noise(n as usize + 100)));
            }
            if n < 6 {
                edges.push((n, n + 3, 1.0 + noise(n as usize + 200)));
            }
        }
        let chosen = label_graph(&cost, labels, &edges, None);
        let own: f64 = (0..nodes).map(|n| f64::from(cost[n * labels + usize::from(chosen[n])])).sum();
        let cut: f64 = edges.iter().filter(|e| chosen[e.0 as usize] != chosen[e.1 as usize]).map(|e| f64::from(e.2)).sum();
        let best = exhaustive(&cost, labels, &edges);
        assert!(own + cut <= best * 1.05 + 1e-6, "{} vs best {best}", own + cut);
    }
}
