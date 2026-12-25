//! How the operators of each algorithm are connected, and where to draw them.

use std::sync::OnceLock;

use dexide_core::engine::fm::ALGORITHMS;

/// An algorithm as a drawing. Operators are numbered 1 to 6.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Column and row for each operator; row 0 is at the bottom, where the sound comes out.
    pub at: [(f32, usize); 6],
    /// Pairs of operators, the first shaping the second.
    pub links: Vec<(usize, usize)>,
    pub heard: [bool; 6],
    /// Where the feedback comes from and where it goes.
    pub feedback: (usize, usize),
    pub columns: usize,
    pub rows: usize,
}

impl Layout {
    /// The operators that this one shapes.
    pub fn targets(&self, op: usize) -> impl Iterator<Item = usize> + '_ {
        self.links.iter().filter(move |l| l.0 == op).map(|l| l.1)
    }

    fn sources(&self, op: usize) -> Vec<usize> {
        let mut v: Vec<usize> = self.links.iter().filter(|l| l.1 == op).map(|l| l.0).collect();
        v.sort();
        v
    }
}

/// `algorithm` counts from 0.
pub fn layout(algorithm: usize) -> &'static Layout {
    static L: OnceLock<Vec<Layout>> = OnceLock::new();
    &L.get_or_init(|| ALGORITHMS.iter().map(|a| build(*a)).collect())[algorithm & 31]
}

fn build(wiring: [u8; 6]) -> Layout {
    let mut l = Layout::default();
    // Follow the signal from operator 6 down, noting who has written to each bus.
    let mut bus: [Vec<usize>; 3] = Default::default();
    for (i, flags) in wiring.iter().enumerate() {
        let op = 6 - i;
        let (input, output) = ((flags >> 4 & 3) as usize, (flags & 3) as usize);
        if input != 0 {
            l.links.extend(bus[input].iter().map(|from| (*from, op)));
        }
        if flags & 4 == 0 {
            bus[output].clear();
        }
        bus[output].push(op);
        l.heard[op - 1] = output == 0;
        if flags & 0x40 != 0 {
            l.feedback = (op, op);
        }
        if flags & 0x80 != 0 {
            l.feedback.0 = op;
        }
    }

    let mut placed = [false; 6];
    let mut column = 0.0;
    for op in (1..=6).filter(|op| l.heard[op - 1]).collect::<Vec<_>>() {
        place(&mut l, &mut placed, &mut column, op, 0);
    }
    // An operator that shapes several others sits above the middle of them.
    for op in 1..=6 {
        if !placed[op - 1] {
            let t: Vec<usize> = l.targets(op).collect();
            let x = t.iter().map(|t| l.at[t - 1].0).sum::<f32>() / t.len() as f32;
            let row = t.iter().map(|t| l.at[t - 1].1).max().unwrap_or(0) + 1;
            l.at[op - 1] = (x, row);
            placed[op - 1] = true;
        }
    }
    l.columns = column as usize;
    l.rows = l.at.iter().map(|a| a.1).max().unwrap_or(0) + 1;
    l
}

fn place(l: &mut Layout, placed: &mut [bool; 6], column: &mut f32, op: usize, row: usize) {
    placed[op - 1] = true;
    let own: Vec<usize> = l.sources(op).into_iter().filter(|s| l.targets(*s).count() == 1).collect();
    let x = if own.is_empty() {
        *column += 1.0;
        *column - 1.0
    } else {
        for s in &own {
            place(l, placed, column, *s, row + 1);
        }
        own.iter().map(|s| l.at[s - 1].0).sum::<f32>() / own.len() as f32
    };
    l.at[op - 1] = (x, row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algorithm_5_is_three_pairs() {
        let l = layout(4);
        let mut links = l.links.clone();
        links.sort();
        assert_eq!(links, [(2, 1), (4, 3), (6, 5)]);
        assert_eq!(l.heard, [true, false, true, false, true, false]);
        assert_eq!(l.feedback, (6, 6));
        assert_eq!((l.columns, l.rows), (3, 2));
    }

    #[test]
    fn long_feedback_loops() {
        assert_eq!(layout(3).feedback, (4, 6));
        assert_eq!(layout(5).feedback, (5, 6));
    }

    #[test]
    fn nothing_overlaps() {
        for a in 0..32 {
            let l = layout(a);
            for i in 0..6 {
                for j in 0..i {
                    let ((x1, y1), (x2, y2)) = (l.at[i], l.at[j]);
                    assert!(y1 != y2 || (x1 - x2).abs() >= 0.99, "algorithm {}: {} and {}", a + 1, i + 1, j + 1);
                }
            }
            // Every operator is heard or shapes something.
            assert!((1..=6).all(|op| l.heard[op - 1] || l.targets(op).count() > 0));
        }
    }
}
