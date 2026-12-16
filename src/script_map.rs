//! Where the editor's map of the project draws each script: those that use
//! each other close together, and each near the others of its folder. Done
//! here, as it takes GDScript seconds on a large project.

use std::collections::HashMap;

/// How far apart two linked scripts settle.
const LINK_LENGTH: f64 = 60.0;
const PUSH: f64 = 1600.0;
/// The map is wider than it is tall, as the dock is.
const PULL: (f64, f64) = (0.006, 0.02);
const FOLDER_PULL: f64 = 0.03;
/// Passes over every pair of scripts: fewer on a very large project.
const PASSES: (usize, usize) = (60, 360);
const PAIRS: usize = 150_000_000;

/// The folder each script belongs to on the map: the first one that tells
/// the project's scripts apart. With all of them in `src/`, that is `ui` for
/// `src/ui/hud.gd`. "" for a script outside any.
pub fn folders(paths: &[String]) -> Vec<String> {
    let split = |path: &String| -> Vec<String> {
        let mut parts: Vec<String> = path.split('/').map(str::to_string).collect();
        parts.pop();
        parts
    };
    let mut folders: Vec<Vec<String>> = paths.iter().map(split).collect();
    while let Some(first) = folders.first().and_then(|parts| parts.first()).cloned()
        && folders.iter().all(|parts| parts.first() == Some(&first))
        && folders.iter().any(|parts| parts.len() > 1)
    {
        for parts in &mut folders {
            parts.remove(0);
        }
    }
    folders
        .into_iter()
        .map(|parts| parts.into_iter().next().unwrap_or_default())
        .collect()
}

/// The place of each script, from its folder and the links between scripts,
/// by index; `None` for one without a link. The same project gives the same
/// map.
pub fn places(folders: &[String], links: &[(usize, usize)]) -> Vec<Option<(f64, f64)>> {
    let mut linked = vec![false; folders.len()];
    for (from, to) in links {
        linked[*from] = true;
        linked[*to] = true;
    }
    // Around a circle, folder by folder.
    let mut order: Vec<usize> = (0..folders.len()).filter(|i| linked[*i]).collect();
    order.sort_by(|a, b| folders[*a].cmp(&folders[*b]).then(a.cmp(b)));
    let count = order.len();
    let mut at: Vec<(f64, f64)> = (0..count)
        .map(|i| {
            let angle = i as f64 / count as f64 * std::f64::consts::TAU;
            (angle.cos() * 300.0, angle.sin() * 300.0)
        })
        .collect();
    let index: HashMap<usize, usize> = order.iter().enumerate().map(|(i, s)| (*s, i)).collect();
    let links: Vec<(usize, usize)> = links.iter().map(|(a, b)| (index[a], index[b])).collect();

    let mut speed = vec![(0.0, 0.0); count];
    let passes = (PAIRS / (count * count).max(1)).clamp(PASSES.0, PASSES.1);
    for pass in 0..passes {
        let heat = 1.0 - pass as f64 / passes as f64;
        let mut centers: HashMap<&str, (f64, f64, f64)> = HashMap::new();
        for (i, script) in order.iter().enumerate() {
            let center = centers.entry(&folders[*script]).or_default();
            *center = (center.0 + at[i].0, center.1 + at[i].1, center.2 + 1.0);
        }
        for i in 0..count {
            for j in i + 1..count {
                let (dx, dy) = (at[i].0 - at[j].0, at[i].1 - at[j].1);
                let square = (dx * dx + dy * dy).max(25.0);
                let force = PUSH / (square * square.sqrt());
                speed[i].0 += dx * force;
                speed[i].1 += dy * force;
                speed[j].0 -= dx * force;
                speed[j].1 -= dy * force;
            }
            let (x, y, scripts) = centers[folders[order[i]].as_str()];
            speed[i].0 += (x / scripts - at[i].0) * FOLDER_PULL - at[i].0 * PULL.0;
            speed[i].1 += (y / scripts - at[i].1) * FOLDER_PULL - at[i].1 * PULL.1;
        }
        for (a, b) in &links {
            let (dx, dy) = (at[*b].0 - at[*a].0, at[*b].1 - at[*a].1);
            let length = (dx * dx + dy * dy).sqrt().max(1.0);
            let force = (length - LINK_LENGTH) * 0.03 / length;
            speed[*a].0 += dx * force;
            speed[*a].1 += dy * force;
            speed[*b].0 -= dx * force;
            speed[*b].1 -= dy * force;
        }
        for (at, speed) in at.iter_mut().zip(&mut speed) {
            at.0 += speed.0.clamp(-30.0, 30.0) * heat;
            at.1 += speed.1.clamp(-30.0, 30.0) * heat;
            *speed = (speed.0 * 0.5, speed.1 * 0.5);
        }
    }
    let mut places = vec![None; folders.len()];
    for (script, (x, y)) in order.into_iter().zip(at) {
        places[script] = Some((x.round(), y.round()));
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn folders_skip_the_ones_all_scripts_share() {
        assert_eq!(
            folders(&strings(&[
                "src/ui/hud.gd",
                "src/ui/menu/a.gd",
                "src/main.gd"
            ])),
            ["ui", "ui", ""]
        );
        assert_eq!(folders(&strings(&["ui/hud.gd", "main.gd"])), ["ui", ""]);
        assert_eq!(folders(&strings(&["src/a.gd", "src/b.gd"])), ["src", "src"]);
        assert!(folders(&[]).is_empty());
    }

    #[test]
    fn linked_scripts_are_closer_than_others() {
        // Two groups of three, with one link between them, and a script alone.
        let folders = strings(&["a", "a", "a", "b", "b", "b", "c"]);
        let links = [(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)];
        let places = places(&folders, &links);
        assert_eq!(places[6], None);
        assert_eq!(places, super::places(&folders, &links));
        let distance = |a: usize, b: usize| {
            let (a, b) = (places[a].unwrap(), places[b].unwrap());
            (a.0 - b.0).hypot(a.1 - b.1)
        };
        assert!(distance(0, 1) < distance(0, 4), "{places:?}");
        assert!(distance(4, 5) < distance(1, 5), "{places:?}");
        assert!(distance(0, 1) > 20.0, "{places:?}");
    }
}
