//! What to look for, as words that must all match: `type:Light3D energy>3`.

use super::index::Entry;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Test {
    Equal,
    Different,
    More,
    Less,
    MoreOrEqual,
    LessOrEqual,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Term {
    Name(String),
    /// The class or one it extends, a `class_name` included.
    Type(String),
    Script(String),
    Scene(String),
    Group(String),
    /// The node has this property.
    Has(String),
    Property(String, Test, String),
}

/// What Godot says of a class and its script.
#[derive(Clone, Debug, Default, serde::Deserialize, PartialEq)]
pub(crate) struct ClassInfo {
    pub(crate) parents: Vec<String>,
    /// The default of each property asked, none when it is a resource.
    pub(crate) values: HashMap<String, Option<String>>,
}

/// Where the value of a node comes from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Origin {
    Own,
    Scene(String),
    Default,
}

fn words(text: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut depth) = (Vec::new(), String::new(), false, 0usize);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && !quoted && depth == 0 {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

pub(crate) fn parse(text: &str) -> Vec<Term> {
    const TESTS: [(&str, Test); 6] = [(">=", Test::MoreOrEqual), ("<=", Test::LessOrEqual), ("!=", Test::Different), ("=", Test::Equal), (">", Test::More), ("<", Test::Less)];
    let term = |word: String| {
        if let Some((key, value)) = word.split_once(':')
            && !key.contains(['=', '<', '>'])
        {
            let value = value.trim_matches('"').to_owned();
            return match key.to_lowercase().as_str() {
                "type" => Term::Type(value),
                "script" => Term::Script(value.to_lowercase()),
                "scene" | "scène" => Term::Scene(value.to_lowercase()),
                "group" | "groupe" => Term::Group(value.to_lowercase()),
                "prop" => Term::Has(value),
                _ => Term::Name(word.to_lowercase()),
            };
        }
        let at = word.find(['=', '<', '>', '!']).filter(|at| *at > 0);
        if let Some((key, rest)) = at.map(|at| word.split_at(at))
            && let Some((sign, test)) = TESTS.iter().find(|(sign, _)| rest.starts_with(sign))
        {
            return Term::Property(key.into(), *test, rest[sign.len()..].into());
        }
        Term::Name(word.trim_matches('"').to_lowercase())
    };
    words(text).into_iter().map(term).collect()
}

/// The properties a search has to know, the last one first.
pub(crate) fn properties(terms: &[Term]) -> Vec<String> {
    let name = |term: &Term| match term {
        Term::Property(name, ..) | Term::Has(name) => Some(name.clone()),
        _ => None,
    };
    terms.iter().rev().filter_map(name).collect()
}

/// The value of a property for a node, and who gives it. None when the node
/// has no such property.
pub(crate) fn value(entry: &Entry, info: Option<&ClassInfo>, name: &str) -> Option<(Option<String>, Origin)> {
    if let Some(value) = entry.own.get(name) {
        return Some((Some(value.clone()), Origin::Own));
    }
    if let Some((value, scene)) = entry.base.get(name) {
        return Some((Some(value.clone()), Origin::Scene(scene.clone())));
    }
    info?.values.get(name).map(|value| (value.clone(), Origin::Default))
}

fn plain(value: &str) -> String {
    let value = value.trim();
    let value = value.strip_prefix(['&', '^']).filter(|rest| rest.starts_with('"')).unwrap_or(value);
    value.trim_matches('"').chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

pub(crate) fn passes(value: &str, test: Test, wanted: &str) -> bool {
    let (value, wanted) = (plain(value), plain(wanted));
    let numbers = value.parse::<f64>().ok().zip(wanted.parse::<f64>().ok());
    match test {
        // A file is named without its folder.
        Test::Equal | Test::Different => {
            let same = numbers.map_or_else(
                || value == wanted || !wanted.is_empty() && value.starts_with("res://") && value.contains(&wanted),
                |(value, wanted)| (value - wanted).abs() <= 1e-6 * wanted.abs().max(1.),
            );
            same == (test == Test::Equal)
        }
        Test::More => numbers.is_some_and(|(value, wanted)| value > wanted),
        Test::Less => numbers.is_some_and(|(value, wanted)| value < wanted),
        Test::MoreOrEqual => numbers.is_some_and(|(value, wanted)| value >= wanted),
        Test::LessOrEqual => numbers.is_some_and(|(value, wanted)| value <= wanted),
    }
}

pub(crate) fn matches(entry: &Entry, info: Option<&ClassInfo>, terms: &[Term]) -> bool {
    terms.iter().all(|term| match term {
        Term::Name(text) => entry.name.to_lowercase().contains(text) || entry.path == "." && text == ".",
        Term::Type(class) => entry.class.eq_ignore_ascii_case(class) || info.is_some_and(|info| info.parents.iter().any(|parent| parent.eq_ignore_ascii_case(class))),
        Term::Script(text) => !entry.script.is_empty() && entry.script.to_lowercase().contains(text),
        Term::Scene(text) => entry.scene.to_lowercase().contains(text),
        Term::Group(text) => entry.groups.iter().any(|group| group.to_lowercase() == *text),
        Term::Has(name) => value(entry, info, name).is_some(),
        Term::Property(name, test, wanted) => match value(entry, info, name) {
            Some((Some(value), _)) => passes(&value, *test, wanted),
            // An empty slot: `mesh=null` finds it.
            Some((None, _)) => passes("null", *test, wanted),
            None => false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_words_values_and_quotes() {
        let terms = parse("Lamp type:Light3D light_energy>=2.5 text=\"Deux mots\" size!=Vector2(1, 2) prop:visible groupe:Enemies");
        assert_eq!(
            terms,
            [
                Term::Name("lamp".into()),
                Term::Type("Light3D".into()),
                Term::Property("light_energy".into(), Test::MoreOrEqual, "2.5".into()),
                Term::Property("text".into(), Test::Equal, "\"Deux mots\"".into()),
                Term::Property("size".into(), Test::Different, "Vector2(1, 2)".into()),
                Term::Has("visible".into()),
                Term::Group("enemies".into()),
            ]
        );
        assert_eq!(properties(&terms), ["visible", "size", "text", "light_energy"]);
    }

    #[test]
    fn compares_numbers_texts_and_files() {
        assert!(passes("37", Test::Equal, "37.0") && passes("2.0", Test::More, "1") && !passes("abc", Test::More, "1"));
        assert!(passes("Vector2(1, 2)", Test::Equal, "Vector2(1,2)") && passes("&\"Hud\"", Test::Equal, "hud"));
        assert!(passes("res://a/mob.gd", Test::Equal, "mob.gd") && passes("true", Test::Different, "false"));
    }

    #[test]
    fn finds_by_default_value_and_parent_class() {
        let entry = Entry { name: "Lamp".into(), class: "OmniLight3D".into(), ..Entry::default() };
        let info = ClassInfo { parents: vec!["OmniLight3D".into(), "Light3D".into()], values: HashMap::from([("light_energy".into(), Some("1.0".into()))]) };
        let found = |text: &str| matches(&entry, Some(&info), &parse(text));
        assert!(found("type:light3d light_energy=1") && found("lam prop:light_energy"));
        assert!(!found("type:Camera3D") && !found("fov>1") && !found("light_energy>1"));
    }
}
