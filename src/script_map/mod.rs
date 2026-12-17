//! The editor's map of the project: the groups each script belongs to, the
//! size of its circle and where it is drawn. Done here, as it takes GDScript
//! seconds on a large project.
//!
//! A script has two groups: its folder, and the scripts it is most linked to
//! (gdhealth's communities). The map has a layout for each.

pub mod files;
mod layout;
mod quadtree;

use std::collections::{BTreeMap, HashMap, HashSet};

pub use layout::places;

/// A folder with more scripts than this share of them, and than
/// `SPLIT_SCRIPTS`, is shown as its subfolders: one folder holding most of a
/// project tells nothing.
const SPLIT_SHARE: f64 = 0.25;
const SPLIT_SCRIPTS: usize = 8;
/// A subfolder with fewer scripts stays in its folder's group.
const MIN_GROUP: usize = 3;
/// The most groups of `MIN_GROUP` scripts or more splitting makes; smaller
/// ones share the map's grey.
const MAX_GROUPS: usize = 16;
/// A community is named after one folder when this share of its scripts is
/// in it, else after the two it has most scripts in.
const NAMED_SHARE: f64 = 0.6;
/// The group of the scripts linked to no other.
pub const UNLINKED: &str = "no links";

/// The group of the files in none of one's own groups.
pub const UNGROUPED: &str = "not grouped";

/// The group of one's own each of `paths` is in, from `groups`: name -> the
/// folders, files or patterns of its files. A path in several is in the
/// group whose matching entry is the longest: `ui/hud/` wins over `ui/`.
pub fn custom_groups(paths: &[String], groups: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let entries: Vec<(&str, usize, Matcher)> = (groups.iter())
        .flat_map(|(name, entries)| {
            entries.iter().filter_map(move |entry| {
                let entry = entry.trim().trim_start_matches("res://");
                Some((name.as_str(), entry.len(), Matcher::new(entry)?))
            })
        })
        .collect();
    (paths.iter())
        .map(|path| {
            (entries.iter())
                .filter(|(_, _, matcher)| matcher.matches(path))
                .max_by_key(|(_, length, _)| *length)
                .map_or(UNGROUPED, |(name, ..)| name)
                .to_string()
        })
        .collect()
}

/// A folder or file, or a pattern with `*`, `?` or `[`.
enum Matcher {
    Prefix(String),
    Pattern(globset::GlobMatcher),
}

impl Matcher {
    fn new(entry: &str) -> Option<Matcher> {
        if entry.is_empty() {
            return None;
        }
        if entry.contains(['*', '?', '[']) {
            let glob = globset::GlobBuilder::new(entry)
                .literal_separator(true)
                .build()
                .ok()?;
            return Some(Matcher::Pattern(glob.compile_matcher()));
        }
        Some(Matcher::Prefix(entry.trim_end_matches('/').to_string()))
    }

    fn matches(&self, path: &str) -> bool {
        match self {
            Matcher::Prefix(prefix) => {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }
            Matcher::Pattern(glob) => glob.is_match(path),
        }
    }
}

/// The radius of the circle of a script `lines` long, at 100%.
pub fn radius(lines: usize) -> f64 {
    (4.0 + (lines as f64).sqrt() / 3.0).min(14.0)
}

/// The folder each script is grouped in, from the project's root: the first
/// one that tells the project's scripts apart, or a subfolder of one that
/// would hold too many. With all of them in `src/`, that is `ui` for
/// `src/ui/hud.gd`, or `ui/menus` for `src/ui/menus/pause.gd` when `ui`
/// holds most scripts. "" for a script outside any.
pub fn folders(paths: &[String]) -> Vec<String> {
    let mut folders: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| {
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            parts
        })
        .collect();
    while let Some(first) = folders.first().and_then(|parts| parts.first()).copied()
        && folders.iter().all(|parts| parts.first() == Some(&first))
        && folders.iter().any(|parts| parts.len() > 1)
    {
        for parts in &mut folders {
            parts.remove(0);
        }
    }
    let mut depth: Vec<usize> = folders.iter().map(|parts| parts.len().min(1)).collect();
    let limit = SPLIT_SCRIPTS.max((folders.len() as f64 * SPLIT_SHARE) as usize);
    let groups = |depth: &[usize]| -> BTreeMap<Vec<&str>, Vec<usize>> {
        let mut groups: BTreeMap<Vec<&str>, Vec<usize>> = BTreeMap::new();
        for (i, parts) in folders.iter().enumerate() {
            groups
                .entry(parts[..depth[i]].to_vec())
                .or_default()
                .push(i);
        }
        groups
    };
    let counted = |groups: &BTreeMap<Vec<&str>, Vec<usize>>| {
        groups
            .values()
            .filter(|scripts| scripts.len() >= MIN_GROUP)
            .count()
    };
    loop {
        let now = groups(&depth);
        let mut largest: Vec<&Vec<usize>> = now.values().collect();
        largest.sort_by_key(|scripts| std::cmp::Reverse(scripts.len()));
        // The largest folder whose subfolders can be groups of their own.
        let split = largest
            .into_iter()
            .take_while(|scripts| scripts.len() > limit)
            .find_map(|scripts| {
                let mut subfolders: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
                for &i in scripts {
                    if let Some(sub) = folders[i].get(depth[i]) {
                        subfolders.entry(sub).or_default().push(i);
                    }
                }
                let mut deeper = depth.clone();
                for scripts in subfolders.values().filter(|s| s.len() >= MIN_GROUP) {
                    for &i in scripts {
                        deeper[i] += 1;
                    }
                }
                let changed = deeper != depth;
                (changed && counted(&groups(&deeper)) <= MAX_GROUPS).then_some(deeper)
            });
        match split {
            Some(deeper) => depth = deeper,
            None => break,
        }
    }
    (0..folders.len())
        .map(|i| folders[i][..depth[i]].join("/"))
        .collect()
}

/// The name of each script's community, among those linked to another:
/// that of the folder (see `folders`) most of its scripts are in, else of
/// the two it has most scripts in, made unique. Without a community, a
/// linked script's group is its folder.
pub fn clusters(communities: &[Option<usize>], folders: &[String], linked: &[bool]) -> Vec<String> {
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut names: Vec<String> = (0..folders.len())
        .map(|i| {
            if !linked[i] {
                return UNLINKED.to_string();
            }
            match communities[i] {
                Some(community) => {
                    members.entry(community).or_default().push(i);
                    String::new()
                }
                None => short(&folders[i]).to_string(),
            }
        })
        .collect();
    let mut groups: Vec<Vec<usize>> = members.into_values().collect();
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    let mut taken: HashSet<String> = names.iter().cloned().collect();
    for scripts in groups {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for &i in &scripts {
            *counts.entry(short(&folders[i])).or_default() += 1;
        }
        let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let base = match counts.as_slice() {
            [(first, count), (second, _), ..]
                if (*count as f64) < scripts.len() as f64 * NAMED_SHARE =>
            {
                format!("{first} + {second}")
            }
            [(first, _), ..] => first.to_string(),
            [] => String::new(),
        };
        let mut name = base.clone();
        let mut number = 2;
        while taken.contains(&name) {
            name = format!("{base} {number}");
            number += 1;
        }
        taken.insert(name.clone());
        for i in scripts {
            names[i] = name.clone();
        }
    }
    names
}

/// A folder as the map names it: its last part, "res://" for the root.
fn short(folder: &str) -> &str {
    match folder.rsplit('/').next() {
        Some("") | None => "res://",
        Some(last) => last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_file_is_in_the_group_of_the_longest_entry_it_matches() {
        let groups = BTreeMap::from([
            ("UI".to_string(), vec!["ui/".to_string()]),
            (
                "HUD".to_string(),
                vec!["res://ui/hud".to_string(), "**/*_hud.gd".to_string()],
            ),
        ]);
        let paths = [
            "ui/menu.gd",
            "ui/hud/bar.gd",
            "game/player_hud.gd",
            "uix/a.gd",
        ]
        .map(String::from);
        assert_eq!(
            custom_groups(&paths, &groups),
            ["UI", "HUD", "HUD", UNGROUPED]
        );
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
    fn a_folder_with_most_scripts_is_shown_as_its_subfolders() {
        let mut paths: Vec<String> = (0..12)
            .map(|i| format!("game/{}/s{i}.gd", ["actors", "combat"][i % 2]))
            .collect();
        // Too few to be a group of their own.
        paths.push("game/debug/d.gd".into());
        paths.push("game/main.gd".into());
        paths.push("ui/hud.gd".into());
        let folders = folders(&paths);
        assert_eq!(folders[0], "game/actors");
        assert_eq!(folders[1], "game/combat");
        assert_eq!(folders[12..], ["game", "game", "ui"]);
    }

    #[test]
    fn a_community_is_named_after_the_folder_most_of_its_scripts_are_in() {
        let folders = strings(&["game/combat", "game/combat", "ui", "ui", "ui", "game"]);
        let communities = [Some(0), Some(0), Some(0), Some(1), Some(1), None];
        let linked = [true, true, true, true, true, false];
        assert_eq!(
            clusters(&communities, &folders, &linked),
            ["combat", "combat", "combat", "ui", "ui", UNLINKED]
        );
        // No folder holds most of a community.
        let communities = [Some(0), Some(0), Some(0), Some(0), Some(1), Some(1)];
        assert_eq!(
            clusters(&communities, &folders, &[true; 6]),
            [
                "combat + ui",
                "combat + ui",
                "combat + ui",
                "combat + ui",
                "game + ui",
                "game + ui"
            ]
        );
        let folders = strings(&["ui", "ui", "ui", "ui"]);
        let communities = [Some(0), Some(0), Some(1), Some(1)];
        assert_eq!(
            clusters(&communities, &folders, &[true; 4]),
            ["ui", "ui", "ui 2", "ui 2"]
        );
    }
}
