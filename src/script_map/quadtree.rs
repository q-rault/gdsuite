//! How hard the other scripts push one away, without measuring each pair: a
//! group far enough away pushes as one script as heavy as all of them
//! (Barnes and Hut's approximation), which takes the layout from n² to
//! n log n.

/// A group of scripts this much farther away than it is wide pushes as one.
const FAR: f64 = 1.2;
/// Deeper than this, scripts at the same place stay in one square.
const MAX_DEPTH: usize = 24;
const NONE: u32 = u32::MAX;

pub struct Tree {
    squares: Vec<Square>,
    /// The scripts, square by square: a square's are `order[start..end]`.
    order: Vec<usize>,
}

struct Square {
    /// Its corner and width.
    x: f64,
    y: f64,
    width: f64,
    /// Its scripts' number and their middle.
    mass: f64,
    middle: (f64, f64),
    start: usize,
    end: usize,
    children: [u32; 4],
}

impl Tree {
    pub fn new(at: &[(f64, f64)]) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in at {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        let width = (right - left).max(bottom - top).max(1.0);
        let mut tree = Tree {
            squares: Vec::with_capacity(at.len() * 2),
            order: (0..at.len()).collect(),
        };
        if !at.is_empty() {
            tree.split(at, (left, top, width), 0, at.len(), 0);
        }
        tree
    }

    /// Adds the square of `order[start..end]`, and those within it.
    fn split(
        &mut self,
        at: &[(f64, f64)],
        (x, y, width): (f64, f64, f64),
        start: usize,
        end: usize,
        depth: usize,
    ) -> u32 {
        let scripts = &self.order[start..end];
        let mass = scripts.len() as f64;
        let sum = scripts
            .iter()
            .fold((0.0, 0.0), |sum, &i| (sum.0 + at[i].0, sum.1 + at[i].1));
        let index = self.squares.len();
        self.squares.push(Square {
            x,
            y,
            width,
            mass,
            middle: (sum.0 / mass, sum.1 / mass),
            start,
            end,
            children: [NONE; 4],
        });
        if end - start <= 1 || depth >= MAX_DEPTH {
            return index as u32;
        }
        let half = width / 2.0;
        let quarter =
            |i: usize| usize::from(at[i].0 >= x + half) + 2 * usize::from(at[i].1 >= y + half);
        let mut quarters: [Vec<usize>; 4] = Default::default();
        for &i in &self.order[start..end] {
            quarters[quarter(i)].push(i);
        }
        let mut from = start;
        for (q, scripts) in quarters.into_iter().enumerate() {
            if scripts.is_empty() {
                continue;
            }
            let to = from + scripts.len();
            self.order[from..to].copy_from_slice(&scripts);
            let corner = (x + half * (q % 2) as f64, y + half * (q / 2) as f64);
            let child = self.split(at, (corner.0, corner.1, half), from, to, depth + 1);
            self.squares[index].children[q] = child;
            from = to;
        }
        index as u32
    }

    /// The push on script `i` from all the others, `strength` / distance²
    /// from each, no closer than `nearest`.
    pub fn push(&self, i: usize, at: &[(f64, f64)], strength: f64, nearest: f64) -> (f64, f64) {
        let mut push = (0.0, 0.0);
        if self.squares.is_empty() {
            return push;
        }
        let from = |push: &mut (f64, f64), (x, y): (f64, f64), mass: f64| {
            let (dx, dy) = (at[i].0 - x, at[i].1 - y);
            let square = (dx * dx + dy * dy).max(nearest * nearest);
            let force = strength * mass / (square * square.sqrt());
            push.0 += dx * force;
            push.1 += dy * force;
        };
        let mut stack = vec![0u32];
        while let Some(index) = stack.pop() {
            let square = &self.squares[index as usize];
            let leaf = square.children.iter().all(|&child| child == NONE);
            if leaf {
                for &j in &self.order[square.start..square.end] {
                    if j != i {
                        from(&mut push, at[j], 1.0);
                    }
                }
                continue;
            }
            let (dx, dy) = (at[i].0 - square.middle.0, at[i].1 - square.middle.1);
            let inside = at[i].0 >= square.x
                && at[i].0 < square.x + square.width
                && at[i].1 >= square.y
                && at[i].1 < square.y + square.width;
            if !inside && square.width * square.width * FAR * FAR < dx * dx + dy * dy {
                from(&mut push, square.middle, square.mass);
            } else {
                stack.extend(square.children.iter().filter(|&&child| child != NONE));
            }
        }
        push
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_push_is_close_to_that_of_each_pair() {
        let mut seed = 3u64;
        let mut random = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64 * 1000.0
        };
        let at: Vec<(f64, f64)> = (0..500).map(|_| (random(), random())).collect();
        let tree = Tree::new(&at);
        for i in [0, 17, 499] {
            let mut exact = (0.0, 0.0);
            for j in 0..at.len() {
                if j != i {
                    let (dx, dy) = (at[i].0 - at[j].0, at[i].1 - at[j].1);
                    let square = (dx * dx + dy * dy).max(25.0);
                    let force = 1600.0 / (square * square.sqrt());
                    exact = (exact.0 + dx * force, exact.1 + dy * force);
                }
            }
            let near = tree.push(i, &at, 1600.0, 5.0);
            let error = (near.0 - exact.0).hypot(near.1 - exact.1);
            assert!(error < 0.1 * exact.0.hypot(exact.1), "{near:?} {exact:?}");
        }
    }
}
