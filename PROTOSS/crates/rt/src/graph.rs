//! Who works in which order, and who hears whom.

use crate::SLOTS;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Wires into one module.
pub const EDGES: usize = 32;
pub(crate) const GRAPH_WORDS: usize = 2 + SLOTS + SLOTS + SLOTS * EDGES;

/// A wire into a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    /// The slot it comes from.
    pub from: u8,
    /// The first channel there, or the event port.
    pub first: u8,
    /// The first channel here, or the event port.
    pub to: u8,
    /// Audio channels; 0: events.
    pub channels: u8,
    /// What was sent in the period before comes in. The listener works before the one it listens to, so that a wire back
    /// closes no circle.
    pub late: bool,
}

/// Why wires do not make a graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    /// These slots wait for each other.
    Circle(Vec<usize>),
    /// Too many wires into this slot.
    Full(usize),
}

/// A graph, ready to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graph {
    /// The host's slot. Its outputs are there before the first stage, its inputs are taken after the last.
    pub host: Option<u8>,
    /// The slot of the sound card's driver, which wakes the host ([`crate::Driver`]). It has no place in the order.
    pub driver: Option<u8>,
    /// Slots that can work at the same time, stage after stage.
    pub stages: Vec<Vec<u8>>,
    /// The wires into each slot.
    pub edges: Vec<Vec<Edge>>,
}

impl Default for Graph {
    fn default() -> Self {
        Graph { host: None, driver: None, stages: Vec::with_capacity(SLOTS), edges: (0..SLOTS).map(|_| Vec::with_capacity(EDGES)).collect() }
    }
}

impl Graph {
    /// Put slots in order, so that everyone works after those they listen to. `wires` are (into slot, wire).
    pub fn new(host: Option<u8>, slots: &[u8], wires: &[(u8, Edge)]) -> Result<Graph, GraphError> {
        let mut g = Graph { host, ..Graph::default() };
        for (to, e) in wires {
            let l = &mut g.edges[*to as usize];
            if l.len() == EDGES {
                return Err(GraphError::Full(*to as usize));
            }
            l.push(*e);
        }
        // (who, after whom)
        let after: Vec<(u8, u8)> = wires.iter().filter(|(to, e)| !(e.late && *to == e.from)).map(|(to, e)| if e.late { (e.from, *to) } else { (*to, e.from) }).collect();
        let mut left: Vec<u8> = slots.iter().copied().filter(|s| Some(*s) != host).collect();
        while !left.is_empty() {
            let (now, later): (Vec<u8>, Vec<u8>) = left.iter().partition(|s| !after.iter().any(|(who, whom)| who == *s && left.contains(whom)));
            if now.is_empty() {
                return Err(GraphError::Circle(later.into_iter().map(usize::from).collect()));
            }
            g.stages.push(now);
            left = later;
        }
        Ok(g)
    }

    pub(crate) fn pack(&self, w: &[AtomicU32]) {
        let put = |i: usize, v: u32| w[i].store(v, Relaxed);
        put(0, self.host.map_or(0, |h| h as u32 + 1) | self.driver.map_or(0, |d| d as u32 + 1) << 8);
        let mut n = 0;
        for (s, stage) in self.stages.iter().enumerate() {
            for slot in stage {
                put(2 + n, (s as u32) << 8 | *slot as u32);
                n += 1;
            }
        }
        put(1, n as u32);
        for (s, l) in self.edges.iter().enumerate() {
            put(2 + SLOTS + s, l.len() as u32);
            for (i, e) in l.iter().enumerate() {
                put(2 + 2 * SLOTS + s * EDGES + i, u32::from_le_bytes([e.from, e.first, e.to | (e.late as u8) << 7, e.channels]));
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn unpack(w: &[AtomicU32]) -> Graph {
        let mut g = Graph::default();
        g.fill(w, None);
        g
    }

    /// Read a packed graph without allocating. Whatever is in memory, nothing gets out of bounds.
    pub(crate) fn fill(&mut self, w: &[AtomicU32], only: Option<usize>) {
        let get = |i: usize| w[i].load(Relaxed);
        let one = |v: u32| (v & 0xFF).checked_sub(1).map(|h| h as u8 % SLOTS as u8);
        (self.host, self.driver) = (one(get(0)), one(get(0) >> 8));
        self.stages.iter_mut().for_each(Vec::clear);
        for v in (0..get(1).min(SLOTS as u32) as usize).map(|i| get(2 + i)) {
            let stage = (v >> 8) as usize % SLOTS;
            if self.stages.len() <= stage {
                self.stages.resize_with(stage + 1, || Vec::with_capacity(SLOTS));
            }
            self.stages[stage].push(v as u8 % SLOTS as u8);
        }
        for s in only.map_or(0..SLOTS, |s| s..s + 1) {
            self.edges[s].clear();
            for i in 0..get(2 + SLOTS + s).min(EDGES as u32) as usize {
                let [from, first, to, channels] = get(2 + 2 * SLOTS + s * EDGES + i).to_le_bytes();
                self.edges[s].push(Edge { from: from % SLOTS as u8, first: first % 8, to: to % 8, channels: channels.min(8), late: to & 0x80 != 0 });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(from: u8) -> Edge {
        Edge { from, first: 0, to: 0, channels: 2, late: false }
    }
    #[test]
    fn listeners_come_after_those_they_hear() {
        // 1 -> 2 -> 4, 3 -> 4 -> host 0 -> 1
        let w = [(2, e(1)), (4, e(2)), (4, e(3)), (0, e(4)), (1, e(0))];
        let g = Graph { driver: Some(9), ..Graph::new(Some(0), &[0, 1, 2, 3, 4], &w).unwrap() };
        assert_eq!(g.stages, [vec![1, 3], vec![2], vec![4]]);
        let m: Vec<AtomicU32> = (0..GRAPH_WORDS).map(|_| AtomicU32::new(0)).collect();
        g.pack(&m);
        assert_eq!(Graph::unpack(&m), g);
        assert_eq!(Graph::new(None, &[1, 2, 3], &[(1, e(2)), (2, e(1))]), Err(GraphError::Circle(vec![1, 2])));
        // a late wire back: 1 hears in the next period what 2 has sent, and works first
        let g = Graph::new(None, &[2, 1], &[(1, Edge { late: true, ..e(2) }), (2, e(1))]).unwrap();
        assert_eq!(g.stages, [vec![1], vec![2]]);
        g.pack(&m);
        assert_eq!(Graph::unpack(&m).edges, g.edges);
    }
    #[test]
    fn rubbish_in_memory_does_no_harm() {
        let mut r = 1u32;
        let m: Vec<AtomicU32> = (0..GRAPH_WORDS).map(|_| { r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); AtomicU32::new(r) }).collect();
        let g = Graph::unpack(&m);
        assert!(g.edges.iter().flatten().all(|e| e.from < 64 && e.first < 8 && e.to < 8 && e.channels <= 8));
    }
}
