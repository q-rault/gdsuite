//! `check.sh layout`: visits the interface at several window sizes, and says
//! what a person could not reach or read there.
//!
//! - `reach` finds the problems of one frame.
//! - `ink` tells it which texts are cut or shortened.
//! - `visit` opens the panels, the menus and the dialogs, one after the other.
//! - `planted` proves on small layouts that each kind of problem is found.
//!
//! The known problems are in `tests/layout-known.json`, each with its reason.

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

/// How much was looked at. A visit that opens nothing finds nothing either.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Visited {
    screens: usize,
    controls: usize,
    texts: usize,
}

/// What `tests/layout-known.json` holds.
#[derive(Default, Deserialize, Serialize)]
struct Known {
    /// Of the last time the list was made.
    visited: Visited,
    known: Vec<Entry>,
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

    /// The text for a person, and whether the check passes: every problem is
    /// known, every known problem is still there, and the visit saw enough.
    fn against(&self, known: &Known) -> (String, bool) {
        let mut text = String::new();
        let Visited { screens, controls, texts } = self.visited;
        let _ = writeln!(text, "layout: {screens} screens visited, {controls} controls and {texts} texts checked");
        let mut failed = false;
        for (what, now, before) in [("screens", screens, known.visited.screens), ("controls", controls, known.visited.controls), ("texts", texts, known.visited.texts)] {
            if now * 10 < before * 9 || now == 0 {
                failed = true;
                let _ = writeln!(text, "FAIL only {now} {what} instead of {before}: the visit no longer opens everything");
            }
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
        Known { visited: self.visited, known: self.found.iter().map(entry).collect() }
    }
}
