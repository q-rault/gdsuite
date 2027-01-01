use anyhow::{Context, Result, ensure};

struct Point {
    id: i64,
    position: [f32; 3],
    neighbors: Vec<usize>,
}

impl Point {
    fn distance(&self, other: &Self) -> f32 {
        let [x, y, z] = self.position;
        let [a, b, c] = other.position;
        let (dx, dy, dz) = (x - a, y - b, z - c);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    fn link(&mut self, index: usize) {
        if !self.neighbors.contains(&index) {
            self.neighbors.push(index);
        }
    }
}

#[derive(Default)]
pub struct Graph {
    points: Vec<Point>,
}

impl Graph {
    pub fn add(&mut self, id: i64, p: [f32; 3]) -> Result<()> {
        ensure!(id >= 0, "negative AStar3D point ID {id}");
        ensure!(p.iter().all(|v| v.is_finite()), "invalid AStar3D position");
        if let Some(point) = self.points.iter_mut().find(|point| point.id == id) {
            point.position = p;
        } else {
            self.points.push(Point {
                id,
                position: p,
                neighbors: Vec::new(),
            });
        }
        Ok(())
    }

    fn index(&self, id: i64) -> Result<usize> {
        self.points
            .iter()
            .position(|point| point.id == id)
            .with_context(|| format!("unknown AStar3D point ID {id}"))
    }

    pub fn connect(&mut self, a: i64, b: i64, bidirectional: bool) -> Result<()> {
        ensure!(a != b, "cannot connect AStar3D point {a} to itself");
        let a = self.index(a)?;
        let b = self.index(b)?;
        self.points[a].link(b);
        if bidirectional {
            self.points[b].link(a);
        }
        Ok(())
    }

    pub fn path(&self, start: i64, end: i64) -> Result<Vec<i64>> {
        let start = self.index(start)?;
        let end = self.index(end)?;
        let mut cost = vec![f32::INFINITY; self.points.len()];
        let mut estimate = vec![f32::INFINITY; self.points.len()];
        let mut previous = vec![None; self.points.len()];
        let mut open = vec![start];
        cost[start] = 0.0;
        estimate[start] = self.points[start].distance(&self.points[end]);

        // A linear scan keeps priority updates simple for small graphs.
        // On equal estimates, AStar3D prefers the greater cost so far.
        while let Some(slot) = (0..open.len()).min_by(|&a, &b| {
            let (i, j) = (open[a], open[b]);
            estimate[i]
                .total_cmp(&estimate[j])
                .then_with(|| cost[j].total_cmp(&cost[i]))
        }) {
            let current = open.remove(slot);
            if current == end {
                let mut path = vec![self.points[end].id];
                let mut cursor = end;
                while let Some(parent) = previous[cursor] {
                    cursor = parent;
                    path.push(self.points[cursor].id);
                }
                path.reverse();
                return Ok(path);
            }
            for &next in &self.points[current].neighbors {
                let candidate = cost[current] + self.points[current].distance(&self.points[next]);
                if candidate < cost[next] {
                    previous[next] = Some(current);
                    cost[next] = candidate;
                    estimate[next] = candidate + self.points[next].distance(&self.points[end]);
                    if !open.contains(&next) {
                        open.push(next);
                    }
                }
            }
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directed_edges_can_be_made_bidirectional() -> Result<()> {
        let mut graph = Graph::default();
        graph.add(42, [0.0; 3])?;
        graph.add(0, [0.0; 3])?;
        graph.connect(42, 0, false)?;
        assert_eq!(graph.path(42, 42)?, [42]);
        assert_eq!(graph.path(42, 0)?, [42, 0]);
        assert!(graph.path(0, 42)?.is_empty());
        graph.connect(42, 0, true)?;
        graph.connect(42, 0, false)?;
        assert_eq!(graph.path(0, 42)?, [0, 42]);
        Ok(())
    }

    #[test]
    fn moving_a_point_preserves_edges_and_changes_the_shortest_route() -> Result<()> {
        let mut graph = Graph::default();
        for id in 0..4 {
            graph.add(id, [id as f32, 0.0, 0.0])?;
        }
        graph.add(4, [1.0, 0.0, 3.0])?;
        for (a, b) in [(0, 4), (4, 3), (0, 1), (1, 2), (2, 3)] {
            graph.connect(a, b, true)?;
        }
        assert_eq!(graph.path(0, 3)?, [0, 1, 2, 3]);
        graph.add(4, [1.0, 0.0, 0.0])?;
        graph.add(1, [1.0, 4.0, 0.0])?;
        assert_eq!(graph.path(3, 0)?, [3, 4, 0]);
        Ok(())
    }

    #[test]
    fn improves_a_queued_route_before_visiting_it() -> Result<()> {
        let mut graph = Graph::default();
        graph.add(0, [0.0, 0.0, 0.0])?;
        graph.add(1, [5.0, 0.0, 0.0])?;
        graph.add(2, [0.0, 2.0, 0.0])?;
        graph.add(3, [0.0, 4.0, 0.0])?;
        graph.add(4, [10.0, 0.0, 0.0])?;
        // Point 1 looks closer to the goal, but reaching 3 via 2 costs less.
        for (a, b) in [(0, 1), (0, 2), (1, 3), (2, 3), (3, 4)] {
            graph.connect(a, b, false)?;
        }
        assert_eq!(graph.path(0, 4)?, [0, 2, 3, 4]);
        Ok(())
    }

    #[test]
    fn rejects_invalid_points_and_edges() -> Result<()> {
        let mut graph = Graph::default();
        assert!(graph.add(-1, [0.0; 3]).is_err());
        assert!(graph.add(1, [f32::NAN; 3]).is_err());
        graph.add(0, [0.0; 3])?;
        assert!(graph.connect(0, 0, true).is_err());
        assert!(graph.connect(0, 1, true).is_err());
        assert!(graph.path(0, 1).is_err());
        assert!(graph.path(1, 1).is_err());
        Ok(())
    }
}
