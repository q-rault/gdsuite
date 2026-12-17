//! Where each script is drawn: those that use each other close together,
//! each near the others of its group, none over another. Those linked to no
//! other are in rows under the map. The same project gives the same map.

use super::quadtree::Tree;

/// How far apart two linked scripts settle, and how hard they pull.
const LINK_LENGTH: f64 = 60.0;
const LINK_PULL: f64 = 0.03;
/// How hard two scripts push each other away, at 1 apart.
const PUSH: f64 = 1600.0;
/// Closer than this, two scripts push as if they were this far.
const NEAREST: f64 = 5.0;
/// Towards the middle: less across, as the map is wider than tall.
const PULL: (f64, f64) = (0.004, 0.016);
/// Towards the middle of its group.
const GROUP_PULL: f64 = 0.1;
/// How far a script moves for a force of 1, and the most it moves in one
/// pass: at first, then less while the forces don't weaken.
const SPEED: f64 = 2.0;
const STEP: f64 = 30.0;
const COOLING: f64 = 0.98;
/// The map is settled when its scripts move less than this in a pass, on
/// average, or after `MAX_PASSES`.
const SETTLED: f64 = 0.05;
const MIN_PASSES: usize = 50;
const MAX_PASSES: usize = 1200;
/// The room between two circles.
const GAP: f64 = 4.0;
/// The room for a script's name, in the rows of those without links.
const NAME_ROOM: f64 = 150.0;
/// The map is at least this many times wider than tall, as the dock is.
const WIDTH: f64 = 2.5;
const MAX_STRETCH: f64 = 1.8;

/// The place of each script, by index, from its group, its radius and the
/// links between scripts.
pub fn places(groups: &[usize], radii: &[f64], links: &[(usize, usize)]) -> Vec<(f64, f64)> {
    let mut linked = vec![false; groups.len()];
    for &(from, to) in links {
        linked[from] = true;
        linked[to] = true;
    }
    let order: Vec<usize> = (0..groups.len()).filter(|&i| linked[i]).collect();
    let mut index = vec![usize::MAX; groups.len()];
    for (k, &i) in order.iter().enumerate() {
        index[i] = k;
    }
    let groups_of: Vec<usize> = order.iter().map(|&i| groups[i]).collect();
    let radii_of: Vec<f64> = order.iter().map(|&i| radii[i]).collect();
    let links: Vec<(usize, usize)> = links
        .iter()
        .map(|&(from, to)| (index[from], index[to]))
        .collect();

    let mut at = start(&groups_of);
    settle(&mut at, &groups_of, &links);
    separate(&mut at, &radii_of);
    widen(&mut at);

    let mut places = vec![(0.0, 0.0); groups.len()];
    for (k, &i) in order.iter().enumerate() {
        places[i] = (at[k].0.round(), at[k].1.round());
    }
    let alone: Vec<usize> = (0..groups.len()).filter(|&i| !linked[i]).collect();
    place_alone(&mut places, &alone, &order, groups, radii);
    places
}

/// Each group around an ellipse, its scripts in a spiral around its middle.
fn start(groups: &[usize]) -> Vec<(f64, f64)> {
    let mut sizes: Vec<(usize, usize)> = Vec::new();
    for &group in groups {
        match sizes.iter_mut().find(|(g, _)| *g == group) {
            Some((_, size)) => *size += 1,
            None => sizes.push((group, 1)),
        }
    }
    sizes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let around = 20.0 * (groups.len() as f64).sqrt();
    let middle = |rank: usize| {
        if sizes.len() == 1 {
            return (0.0, 0.0);
        }
        let angle = rank as f64 / sizes.len() as f64 * std::f64::consts::TAU;
        (angle.cos() * around * WIDTH, angle.sin() * around)
    };
    let mut placed = vec![0usize; sizes.len()];
    groups
        .iter()
        .map(|group| {
            let rank = sizes.iter().position(|(g, _)| g == group).unwrap_or(0);
            let (x, y) = middle(rank);
            let k = placed[rank] as f64;
            placed[rank] += 1;
            // The golden angle spreads the spiral evenly.
            let (distance, angle) = (10.0 * k.sqrt(), k * 2.399_963);
            (x + angle.cos() * distance, y + angle.sin() * distance)
        })
        .collect()
}

/// Moves the scripts until they settle: pushed away from each other, pulled
/// along their links, towards their group and the middle. Each pass moves a
/// script along the forces on it, by no more than a step that grows while
/// the forces weaken and shrinks when they don't (Hu's adaptive cooling).
fn settle(at: &mut [(f64, f64)], groups: &[usize], links: &[(usize, usize)]) {
    let count = at.len();
    if count == 0 {
        return;
    }
    let group_count = groups.iter().max().map_or(0, |max| max + 1);
    let mut step = STEP;
    let mut energy = f64::MAX;
    let mut progress = 0;
    for pass in 0..MAX_PASSES {
        let mut middles = vec![(0.0, 0.0, 0.0); group_count];
        for (i, &group) in groups.iter().enumerate() {
            let middle = &mut middles[group];
            *middle = (middle.0 + at[i].0, middle.1 + at[i].1, middle.2 + 1.0);
        }
        let mut forces = pushes(at);
        for (i, force) in forces.iter_mut().enumerate() {
            let (x, y, scripts) = middles[groups[i]];
            force.0 += (x / scripts - at[i].0) * GROUP_PULL - at[i].0 * PULL.0;
            force.1 += (y / scripts - at[i].1) * GROUP_PULL - at[i].1 * PULL.1;
        }
        for &(a, b) in links {
            let (dx, dy) = (at[b].0 - at[a].0, at[b].1 - at[a].1);
            let length = (dx * dx + dy * dy).sqrt().max(1.0);
            let pull = (length - LINK_LENGTH) * LINK_PULL / length;
            forces[a].0 += dx * pull;
            forces[a].1 += dy * pull;
            forces[b].0 -= dx * pull;
            forces[b].1 -= dy * pull;
        }
        let mut moved = 0.0;
        let mut now = 0.0;
        for (at, force) in at.iter_mut().zip(&forces) {
            let strength = force.0.hypot(force.1);
            now += strength * strength;
            if strength > 0.0 {
                let shift = (strength * SPEED).min(step);
                at.0 += force.0 / strength * shift;
                at.1 += force.1 / strength * shift;
                moved += shift;
            }
        }
        if now < energy {
            progress += 1;
            if progress >= 5 {
                progress = 0;
                step = (step / COOLING).min(STEP);
            }
        } else {
            progress = 0;
            step *= COOLING;
        }
        energy = now;
        if pass >= MIN_PASSES && moved / (count as f64) < SETTLED {
            break;
        }
    }
}

/// The push on each script from all the others, on every core.
fn pushes(at: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let tree = Tree::new(at);
    let mut pushes = vec![(0.0, 0.0); at.len()];
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    let chunk = at.len().div_ceil(cores).max(256);
    std::thread::scope(|scope| {
        for (k, part) in pushes.chunks_mut(chunk).enumerate() {
            let tree = &tree;
            scope.spawn(move || {
                for (offset, push) in part.iter_mut().enumerate() {
                    *push = tree.push(k * chunk + offset, at, PUSH, NEAREST);
                }
            });
        }
    });
    pushes
}

/// Moves apart the circles that overlap, with `GAP` between them.
fn separate(at: &mut [(f64, f64)], radii: &[f64]) {
    let largest = radii.iter().copied().fold(0.0, f64::max);
    let cell = 2.0 * largest + GAP;
    for _ in 0..100 {
        let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
        let cell_of = |(x, y): (f64, f64)| ((x / cell).floor() as i64, (y / cell).floor() as i64);
        for (i, &place) in at.iter().enumerate() {
            cells.entry(cell_of(place)).or_default().push(i);
        }
        let mut shifts = vec![(0.0, 0.0); at.len()];
        let mut overlaps = false;
        for i in 0..at.len() {
            let (cx, cy) = cell_of(at[i]);
            for x in cx - 1..=cx + 1 {
                for y in cy - 1..=cy + 1 {
                    for &j in cells.get(&(x, y)).into_iter().flatten() {
                        if j <= i {
                            continue;
                        }
                        let (dx, dy) = (at[j].0 - at[i].0, at[j].1 - at[i].1);
                        let distance = dx.hypot(dy);
                        let need = radii[i] + radii[j] + GAP;
                        if distance >= need {
                            continue;
                        }
                        overlaps = true;
                        // Two at the same place part along an angle of their own.
                        let (ux, uy) = if distance > 1e-6 {
                            (dx / distance, dy / distance)
                        } else {
                            let angle = (i * 7 + j) as f64;
                            (angle.cos(), angle.sin())
                        };
                        let half = (need - distance) / 2.0;
                        shifts[i] = (shifts[i].0 - ux * half, shifts[i].1 - uy * half);
                        shifts[j] = (shifts[j].0 + ux * half, shifts[j].1 + uy * half);
                    }
                }
            }
        }
        if !overlaps {
            return;
        }
        for (at, shift) in at.iter_mut().zip(shifts) {
            at.0 += shift.0;
            at.1 += shift.1;
        }
    }
}

/// Stretches the map across when it is not as wide as the dock. Circles
/// only move apart.
fn widen(at: &mut [(f64, f64)]) {
    let Some(bounds) = bounds(at.iter().copied()) else {
        return;
    };
    let (width, height) = (bounds.2 - bounds.0, bounds.3 - bounds.1);
    if height <= 0.0 || width >= height * WIDTH {
        return;
    }
    let stretch = (height * WIDTH / width.max(1.0)).min(MAX_STRETCH);
    let middle = (bounds.0 + bounds.2) / 2.0;
    for place in at {
        place.0 = middle + (place.0 - middle) * stretch;
    }
}

/// `(left, top, right, bottom)` of `places`.
fn bounds(places: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64, f64, f64)> {
    places.fold(None, |bounds, (x, y)| {
        let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
        Some((left.min(x), top.min(y), right.max(x), bottom.max(y)))
    })
}

/// The scripts in `alone` in rows under those of `linked`, group by group.
fn place_alone(
    places: &mut [(f64, f64)],
    alone: &[usize],
    linked: &[usize],
    groups: &[usize],
    radii: &[f64],
) {
    let largest = alone.iter().map(|&i| radii[i]).fold(0.0, f64::max);
    // Room for each name, right of its circle.
    let spacing = 2.0 * largest + NAME_ROOM;
    let (left, right, top) = match bounds(linked.iter().map(|&i| places[i])) {
        Some((left, _, right, bottom)) => (left, right, bottom + 40.0 + largest),
        None => (0.0, 0.0, 0.0),
    };
    let width = (right - left).max(spacing * (alone.len() as f64).sqrt().ceil() * 2.0);
    let per_row = ((width / spacing).floor() as usize).max(1);
    let mut sorted = alone.to_vec();
    sorted.sort_by_key(|&i| (groups[i], i));
    for (k, i) in sorted.into_iter().enumerate() {
        let (row, column) = (k / per_row, k % per_row);
        places[i] = (left + column as f64 * spacing, top + row as f64 * spacing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distance(places: &[(f64, f64)], a: usize, b: usize) -> f64 {
        (places[a].0 - places[b].0).hypot(places[a].1 - places[b].1)
    }

    #[test]
    fn linked_scripts_are_closer_than_others() {
        // Two groups of three, with one link between them, and a script alone.
        let groups = [0, 0, 0, 1, 1, 1, 2];
        let links = [(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)];
        let places = places(&groups, &[5.0; 7], &links);
        assert_eq!(places, super::places(&groups, &[5.0; 7], &links));
        assert!(
            distance(&places, 0, 1) < distance(&places, 0, 4),
            "{places:?}"
        );
        assert!(
            distance(&places, 4, 5) < distance(&places, 1, 5),
            "{places:?}"
        );
        assert!(distance(&places, 0, 1) > 20.0, "{places:?}");
        // The script alone is under the others.
        assert!((0..6).all(|i| places[6].1 > places[i].1), "{places:?}");
    }

    /// A project of `count` scripts in groups of 12, linked mostly within.
    fn project(count: usize) -> (Vec<usize>, Vec<f64>, Vec<(usize, usize)>) {
        let mut seed = 7u64;
        let mut random = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let groups: Vec<usize> = (0..count).map(|i| i / 12).collect();
        let radii: Vec<f64> = (0..count).map(|_| 4.0 + (random() % 10) as f64).collect();
        let links = (0..count * 2)
            .map(|i| {
                let from = i % count;
                let to = if random() % 4 == 0 {
                    random() % count
                } else {
                    (from / 12 * 12 + random() % 12).min(count - 1)
                };
                (from, to)
            })
            .filter(|(from, to)| from != to)
            .collect();
        (groups, radii, links)
    }

    #[test]
    fn no_circle_covers_another_on_a_large_project() {
        let (groups, radii, links) = project(1500);
        let places = places(&groups, &radii, &links);
        let mut overlaps = 0;
        for a in 0..places.len() {
            for b in a + 1..places.len() {
                // Rounded to the pixel: half a pixel each.
                if distance(&places, a, b) < radii[a] + radii[b] + GAP - 1.5 {
                    overlaps += 1;
                }
            }
        }
        assert_eq!(overlaps, 0);
        let bounds = bounds(places.iter().copied()).unwrap();
        assert!(
            bounds.2 - bounds.0 > (bounds.3 - bounds.1) * 1.5,
            "{bounds:?}"
        );
    }

    #[test]
    #[ignore = "a measure: cargo test --release script_map -- --ignored --nocapture"]
    fn time_large_projects() {
        for count in [100, 500, 1000, 2000, 5000] {
            let (groups, radii, links) = project(count);
            let started = std::time::Instant::now();
            places(&groups, &radii, &links);
            eprintln!("{count} scripts: {:?}", started.elapsed());
        }
    }
}
