//! `check.sh layout`: visits the interface at several window sizes, and says
//! what a person could not reach or read there.
//!
//! - `reach` finds the problems of one frame.
//! - `ink` tells it which texts are cut or shortened.
//! - `visit` opens the panels, the menus and the dialogs, one after the other.
//! - `planted` proves on small layouts that each kind of problem is found.
//!
//! The known problems are in `tests/layout-known.json`, each with its reason.
//! What the visit must see is in `tests/layout-screens.json`: every screen, and
//! the named controls of each.

mod ink;
pub(crate) mod planted;
mod reach;
mod visit;

pub(crate) use ink::Ink;
pub(crate) use reach::Named;

use reach::{Kind, Problem};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// How much was looked at.
#[derive(Clone, Copy, Debug, Default)]
struct Visited {
    screens: usize,
    controls: usize,
    texts: usize,
}

/// What `tests/layout-known.json` holds.
#[derive(Default, Deserialize, Serialize)]
struct Known {
    known: Vec<Entry>,
}

/// What `tests/layout-screens.json` holds. A visit that opens nothing finds
/// nothing either: it must see all of this again.
#[derive(Clone, Default, Deserialize, Serialize)]
struct Screens {
    /// Every screen is visited at each of them, or at those that all its controls name.
    sizes: Vec<String>,
    /// The controls of each screen, as `NAME` when they show at every size,
    /// or as `NAME @SIZE @SIZE`.
    screens: BTreeMap<String, Vec<String>>,
}

/// One screen of one interface, at every size.
#[derive(Default)]
struct Screen {
    sizes: BTreeSet<String>,
    /// The sizes where it did not open. That is a problem already.
    failed: BTreeSet<String>,
    controls: BTreeMap<String, BTreeSet<String>>,
}

impl Screen {
    /// Whether the width of a text alone can explain that this control is not
    /// there: a row that fits has neither of its arrows, and a header shows its
    /// other name. A row that does not fit still fails: its hidden tabs are problems.
    fn fits_otherwise(&self, control: &str, size: &str) -> bool {
        let seen = |name: &str| self.controls.get(name).is_some_and(|sizes| sizes.contains(size));
        if let Some(row) = control.strip_prefix("strip:").and_then(|name| name.strip_suffix(":left").or_else(|| name.strip_suffix(":right"))) {
            return ["left", "right"].iter().all(|side| !seen(&format!("strip:{row}:{side}")));
        }
        let Some((panel, _)) = control.strip_prefix("title:").and_then(|name| name.split_once(':')) else { return false };
        let title = format!("title:{panel}:");
        self.controls.keys().any(|name| name.starts_with(&title) && seen(name))
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Entry {
    control: String,
    problem: String,
    /// The interfaces and the sizes of the window.
    places: BTreeSet<String>,
    why: String,
}

/// One problem, in every place where it is.
struct Found {
    /// The interfaces and the sizes, and the first screen for each.
    places: BTreeMap<String, String>,
    /// The worst of them.
    problem: Problem,
    /// How many screens show it.
    screens: usize,
}

#[derive(Default)]
struct Report {
    visited: Visited,
    /// How many headers of narrow panels were looked at.
    headers: usize,
    /// The rows whose arrows were tried.
    arrows: BTreeSet<String>,
    screens: BTreeMap<String, Screen>,
    found: BTreeMap<(String, Kind), Found>,
}

impl Report {
    fn add(&mut self, place: &str, screen: &str, problems: Vec<Problem>) {
        for problem in problems {
            let found = self.found.entry((problem.control.clone(), problem.kind)).or_insert_with(|| Found { places: BTreeMap::new(), problem: problem.clone(), screens: 0 });
            found.screens += 1;
            found.places.entry(place.to_owned()).or_insert_with(|| screen.to_owned());
            if problem.serious && !found.problem.serious {
                found.problem = problem;
            }
        }
    }

    /// Keeps that a screen was visited at this size, with the names of its controls.
    fn visit(&mut self, screen: &str, size: &str, opened: bool, controls: Vec<String>) {
        let screen = self.screens.entry(screen.to_owned()).or_default();
        screen.sizes.insert(size.to_owned());
        if !opened {
            screen.failed.insert(size.to_owned());
        }
        for control in controls {
            screen.controls.entry(control).or_default().insert(size.to_owned());
        }
    }

    /// What the visit no longer sees, by name. A control is told once, with all
    /// the screens that lost it: a change of the toolbar is one line. New
    /// controls are only counted, since adding one is no fault.
    ///
    /// The list comes from macOS. Elsewhere (`other_font`), the interfaces in
    /// the system's font have texts of another width: see `Screen::fits_otherwise`.
    fn lost(&self, before: &Screens, other_font: bool) -> (Vec<String>, usize) {
        let mut lines = Vec::new();
        let mut lost = BTreeMap::<&str, Vec<String>>::new();
        let mut new = BTreeSet::new();
        for (name, controls) in &before.screens {
            let screen = self.screens.get(name);
            let listed_at = |size: &String| controls.is_empty() || controls.iter().any(|control| !control.contains(" @") || control.split(" @").skip(1).any(|seen| seen == size));
            for size in before.sizes.iter().filter(|size| listed_at(size)) {
                if !screen.is_some_and(|screen| screen.sizes.contains(size)) {
                    lines.push(format!("the screen “{name}” is no longer visited at {size}"));
                }
            }
            let Some(screen) = screen else { continue };
            let mut listed = BTreeSet::new();
            for control in controls {
                let mut parts = control.split(" @");
                let control = parts.next().unwrap_or_default();
                listed.insert(control);
                let mut sizes: Vec<&str> = parts.collect();
                if sizes.is_empty() {
                    sizes = before.sizes.iter().map(String::as_str).collect();
                }
                let seen = |size: &str| screen.controls.get(control).is_some_and(|sizes| sizes.contains(size));
                // The Godot interface brings its own font.
                let excused = |size: &str| other_font && !name.starts_with("Godot, ") && screen.fits_otherwise(control, size);
                let gone: Vec<_> = sizes.into_iter().filter(|size| screen.sizes.contains(*size) && !screen.failed.contains(*size) && !seen(size) && !excused(size)).collect();
                if !gone.is_empty() {
                    lost.entry(control).or_default().push(format!("{name}, {}", gone.join(", ")));
                }
            }
            new.extend(screen.controls.keys().filter(|control| !listed.contains(control.as_str())));
        }
        lines.extend(self.screens.keys().filter(|name| !before.screens.contains_key(*name)).map(|name| format!("the screen “{name}” is not in the list of screens: add it")));
        for (control, places) in lost {
            let more = if places.len() > 4 { format!("; and {} other screens", places.len() - 4) } else { String::new() };
            lines.push(format!("the control “{control}” is no longer there: {}{more}", places[..places.len().min(4)].join("; ")));
        }
        (lines, new.len())
    }

    /// This visit as a list of screens, one line each.
    fn as_screens(&self, sizes: &[String]) -> String {
        let line = |(name, screen): (&String, &Screen)| {
            let controls: Vec<String> = screen
                .controls
                .iter()
                .map(|(control, seen)| if seen.len() == sizes.len() { control.clone() } else { sizes.iter().filter(|size| seen.contains(*size)).fold(control.clone(), |text, size| text + " @" + size) })
                .collect();
            format!("    {}: {}", serde_json::json!(name), serde_json::json!(controls))
        };
        let screens: Vec<String> = self.screens.iter().map(line).collect();
        format!("{{\n  \"sizes\": {},\n  \"screens\": {{\n{}\n  }}\n}}\n", serde_json::json!(sizes), screens.join(",\n"))
    }

    /// The text for a person, and whether the check passes: every problem is
    /// known, every known problem is still there, and so is every screen.
    fn against(&self, known: &Known, before: &Screens) -> (String, bool) {
        let mut text = String::new();
        let Visited { screens, controls, texts } = self.visited;
        let _ = writeln!(text, "layout: {screens} screens visited, {controls} controls and {texts} texts checked, and {} headers of narrow panels", self.headers);
        let mut failed = false;
        let (lost, new) = self.lost(before, cfg!(not(target_os = "macos")));
        for line in lost {
            failed = true;
            let _ = writeln!(text, "FAIL {line}");
        }
        if new > 0 {
            let _ = writeln!(text, "{new} controls are not in the list of screens yet");
        }
        let mut left: BTreeMap<(&str, &str), &Entry> = known.known.iter().map(|entry| ((entry.control.as_str(), entry.problem.as_str()), entry)).collect();
        if left.len() < known.known.len() {
            failed = true;
            let _ = writeln!(text, "FAIL the known list names the same problem twice");
        }
        let mut listed = 0;
        let mut new: Vec<(&Found, Vec<(&String, &String)>)> = Vec::new();
        for ((control, kind), found) in &self.found {
            let entry = left.remove(&(control.as_str(), kind.words()));
            let places: Vec<_> = found.places.iter().filter(|(place, _)| entry.is_none_or(|entry| !entry.places.contains(*place))).collect();
            if places.is_empty() {
                listed += 1;
            } else {
                new.push((found, places));
            }
            let Some(entry) = entry else { continue };
            for place in entry.places.iter().filter(|place| !found.places.contains_key(*place)) {
                failed = true;
                let _ = writeln!(text, "FAIL no longer {} at {place}, remove the place from the known list: {control}", kind.words());
            }
            if entry.why.trim().is_empty() {
                failed = true;
                let _ = writeln!(text, "FAIL the known list gives no reason for: {control}");
            }
        }
        for ((control, problem), _) in left {
            failed = true;
            let _ = writeln!(text, "FAIL no longer {problem}, remove it from the known list: {control}");
        }
        failed |= !new.is_empty();
        new.sort_by_key(|(found, _)| !found.problem.serious);
        for (found, places) in new {
            let Problem { control, kind, serious, detail, bounds } = &found.problem;
            let _ = writeln!(text, "FAIL {} — {control}: {}", if *serious { "serious" } else { "minor" }, kind.words());
            let _ = writeln!(text, "     {detail}; it is at {:?}", crate::session::numbers(*bounds));
            for (place, screen) in places {
                let _ = writeln!(text, "     {place}, {screen}");
            }
        }
        let _ = writeln!(text, "layout {}: {} problems, {listed} known", if failed { "FAILED" } else { "ok" }, self.found.len());
        (text, !failed)
    }

    /// This report as a known list, with the reasons that were already given.
    fn as_known(&self, before: &Known) -> Known {
        let why = |control: &str, problem: &str| before.known.iter().find(|entry| entry.control == control && entry.problem == problem).map(|entry| entry.why.clone()).unwrap_or_default();
        let entry = |((control, kind), found): (&(String, Kind), &Found)| Entry {
            control: control.clone(),
            problem: kind.words().into(),
            places: found.places.keys().cloned().collect(),
            why: why(control, kind.words()),
        };
        Known { known: self.found.iter().map(entry).collect() }
    }
}
