//! Changes of the tree itself: a node of another class, a branch that becomes
//! a scene of its own, another root, and several names at once.

use super::clipboard::{Brought, bring_resources, rename_references};
use super::duplicate::{copy_block, is_instance, join_path, replace_string_field, resolve_scene_path, split_path, visit_paths};
use super::external::{ExternalFile, declare, drop_unused, place_external, place_sub_resource, references};
use super::reparent::relative_path;
use super::{SceneChange, SceneOperation, find_scene_node, is_local_section, rename, scene_node_path, span, write_header_field};
use gdsyntax::resource::{self, AstNode, Section};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

const UNSAFE: &str = "Impossible de générer une scène valide avec ce changement.";

/// A node as Godot made it in another class, in a scene of its own.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Converted {
    pub(crate) path: String,
    pub(crate) donor: String,
    /// The variables of its script, whose lines stay.
    #[serde(default)]
    pub(crate) kept: Vec<String>,
    /// The signals that the new class does not have.
    #[serde(default)]
    pub(crate) lost: Vec<String>,
}

pub(super) fn sections_of(text: &str) -> Vec<Section> {
    resource::parse(text).file().sections().collect()
}

fn named(section: &Section, kind: &str) -> bool {
    section.name().as_deref() == Some(kind)
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn within(path: &str, ancestor: &str) -> bool {
    path.strip_prefix(ancestor).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Bytes in base64 need a file that says so, as Godot writes it.
fn follow_format(mut text: String, donor: &str) -> String {
    let line = |text: &str| text.lines().next().unwrap_or_default().to_owned();
    if line(donor).contains("format=4")
        && let Some(at) = line(&text).find("format=3")
    {
        text.replace_range(at..at + "format=3".len(), "format=4");
    }
    text
}

/// Puts what came from `donor` where Godot writes it, and drops what `replaced` alone used.
pub(super) fn settle(Brought { mut text, added, ids }: Brought, donor: &str, replaced: &str) -> Result<String, String> {
    for id in added {
        text = place_external(text, &id)?;
    }
    // In the order Godot wrote them: each finds the ones it follows.
    let mut placed: Vec<(Option<usize>, &String)> =
        ids.iter().filter(|((kind, _), _)| kind == "SubResource").map(|((_, old), id)| (donor.find(&format!(" id=\"{old}\"")), id)).collect();
    placed.sort();
    for (_, id) in placed {
        text = place_sub_resource(text, id)?;
    }
    checked(follow_format(drop_unused(text, replaced), donor))
}

/// A field in the header of a section that stands alone.
fn header_field(block: &str, name: &str, wanted: Option<&str>, followers: &[&str]) -> Result<String, String> {
    write_header_field(block, sections_of(block).first().ok_or(UNSAFE)?, name, wanted, followers)
}

fn checked(text: String) -> Result<String, String> {
    if resource::parse(&text).has_errors() { Err(UNSAFE.into()) } else { Ok(text) }
}

/// The lines of a section, without its header.
fn lines(section: &Section, kept: &dyn Fn(&str) -> bool) -> Vec<String> {
    section.properties().filter(|entry| kept(entry.key().as_str())).map(|entry| entry.syntax().text().to_string().trim().to_owned()).collect()
}

/// The text with one node in the class of the only node of its donor, under
/// its own name, with its children, its groups and its script.
pub(super) fn convert(source: &str, scene: &str, converted: &Converted) -> Result<String, String> {
    const REFUSED: &str = "Godot n’a pas pu changer le type de ce nœud.";
    let Converted { path, donor, kept, lost } = converted;
    let sections = sections_of(donor);
    let made = sections.iter().find(|section| scene_node_path(section).as_deref() == Some(".")).ok_or(REFUSED)?;
    let class = made.field_str("type").ok_or(REFUSED)?;
    let node = find_scene_node(source, path)?;
    if !is_local_section(&node) {
        return Err("Ce nœud est hérité ou vient d’une scène instanciée : son type ne change pas ici.".into());
    }
    let new = lines(made, &|_| true);
    let old = source[span(&node)].to_owned();
    let used = new.iter().flat_map(|line| references(line)).collect();
    let brought = bring_resources(source.to_owned(), donor, &sections, used, scene, "")?;
    // The resources moved the node.
    let node = find_scene_node(&brought.text, path)?;
    let mut body = lines(&node, &|key| key == "unique_name_in_owner");
    body.extend(new.iter().map(|line| rename_references(line, &brought.ids)));
    body.extend(lines(&node, &|key| key == "script"));
    body.extend(lines(&node, &|key| kept.iter().any(|kept| kept == key)));
    body.extend(lines(&node, &|key| key.starts_with("metadata/")));
    let whole = span(&node);
    let end = whole.start + brought.text[whole.clone()].trim_end().len();
    let header = brought.text[whole.start..end].lines().next().unwrap_or_default();
    let kind = node.field("type").map(|value| span(&value)).ok_or("Ce nœud n’a pas de classe.")?;
    let header = format!("{}\"{class}\"{}", &header[..kind.start - whole.start], &header[kind.end - whole.start..]);
    let mut text = brought.text.clone();
    text.replace_range(whole.start..end, &std::iter::once(header).chain(body).collect::<Vec<_>>().join(newline(source)));
    let text = settle(Brought { text, ..brought }, donor, &old)?;
    // A connection of a signal that is gone would stop the scene from loading whole.
    let gone: Vec<Range<usize>> = sections_of(&text)
        .iter()
        .filter(|section| named(section, "connection") && section.field_str("from").as_deref() == Some(path) && section.field_str("signal").is_some_and(|signal| lost.contains(&signal)))
        .map(span)
        .collect();
    checked(without(text, gone))
}

/// The text without these sections, nor the blank lines after them.
fn without(mut text: String, mut gone: Vec<Range<usize>>) -> String {
    gone.sort_unstable_by_key(|range| std::cmp::Reverse(range.start));
    for range in gone {
        let end = text[range.end..].find(|letter: char| !letter.is_whitespace()).map_or(text.len(), |at| range.end + at);
        text.replace_range(range.start..end, "");
    }
    let end = text.trim_end().len();
    let last = newline(&text);
    text.truncate(end);
    text + last
}

/// A branch in a scene of its own, and the scene that instances it.
#[derive(Debug)]
pub(crate) struct Branch {
    pub(crate) file: String,
    pub(crate) scene: String,
    /// The connections from outside to a node inside the branch, which none of the scenes can hold.
    pub(crate) dropped: usize,
}

/// Detaches the node `path` with all it holds. `file` is the `res://` path and
/// `uid` the identifier of the new scene. Its root loses its position, which
/// stays on the instance, as in Godot.
pub(super) fn branch(source: &str, path: &str, file: &str, uid: &str) -> Result<Branch, String> {
    if path == "." {
        return Err("La racine est déjà une scène : dupliquez plutôt son fichier.".into());
    }
    let sections = sections_of(source);
    let root = find_scene_node(source, path)?;
    if is_instance(&root) {
        return Err("Ce nœud est déjà une scène instanciée.".into());
    }
    if !is_local_section(&root) {
        return Err("Ce nœud est hérité ou vient d’une scène instanciée : ouvrez sa scène.".into());
    }
    let inside = |node: &str| within(node, path);
    let moved = |node: &str| match node[path.len()..].trim_start_matches('/') {
        "" => ".".to_owned(),
        rest => rest.to_owned(),
    };
    let (mut blocks, mut ends, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let (mut placed, mut dropped, mut old) = (Vec::new(), 0, String::new());
    for section in &sections {
        let mut edits = Vec::new();
        if let Some(node) = scene_node_path(section) {
            if !inside(&node) {
                continue;
            }
            for field in ["parent", "owner"] {
                if let Some(value) = section.field_str(field).filter(|value| inside(value)) {
                    replace_string_field(section, field, &moved(&value), &mut edits);
                }
            }
            old += &source[span(section)];
            if node == path {
                let (block, kept) = new_root(source, section)?;
                blocks.push(block);
                placed = kept;
            } else {
                blocks.push(copy_block(source, span(section), edits));
                gone.push(span(section));
            }
        } else if named(section, "connection") {
            let (from, to) = (section.field_str("from").unwrap_or_default(), section.field_str("to").unwrap_or_default());
            match (inside(&from), inside(&to)) {
                (true, true) => {
                    replace_string_field(section, "from", &moved(&from), &mut edits);
                    replace_string_field(section, "to", &moved(&to), &mut edits);
                    ends.push(copy_block(source, span(section), edits));
                    gone.push(span(section));
                }
                (true, false) if from != path => {
                    dropped += 1;
                    gone.push(span(section));
                }
                (false, true) if to != path => {
                    dropped += 1;
                    gone.push(span(section));
                }
                _ => {}
            }
        } else if named(section, "editable")
            && let Some(node) = section.field_str("path").filter(|node| inside(node))
        {
            replace_string_field(section, "path", &moved(&node), &mut edits);
            ends.push(copy_block(source, span(section), edits));
            gone.push(span(section));
        }
    }

    let newline = newline(source);
    let gap = newline.repeat(2);
    let header = format!("[gd_scene format={} uid=\"{uid}\"]", if source.lines().next().is_some_and(|line| line.contains("format=4")) { 4 } else { 3 });
    let used = blocks.iter().chain(&ends).flat_map(|block| references(block)).collect();
    let mut brought = bring_resources(format!("{header}{gap}{}{newline}", blocks[0]), source, &sections, used, file, "")?;
    let at = sections_of(&brought.text).iter().find(|section| named(section, "node")).map(|section| span(section).start).ok_or(UNSAFE)?;
    let rest: Vec<String> = blocks.iter().chain(&ends).map(|block| rename_references(block, &brought.ids)).collect();
    brought.text.replace_range(at.., &format!("{}{newline}", rest.join(&gap)));
    // Consecutive connections, and the open instances, have no blank line between them.
    let mut new = brought.text;
    for id in brought.added {
        new = place_external(new, &id)?;
    }
    let new = checked(tight(&new))?;

    // The scene keeps the place of the node, as an instance.
    let name = split_path(path).1;
    let instance = [format!("[node name={}", serde_json::json!(name))]
        .into_iter()
        .chain(["parent", "index", "unique_id"].iter().filter_map(|field| {
            let value = root.field(field)?;
            Some(format!("{field}={}", value.syntax().text()))
        }))
        .collect::<Vec<_>>()
        .join(" ");
    let (declared, id, added) = declare(source, &ExternalFile { kind: "PackedScene", uid, path: file })?;
    let shift = declared.len() - source.len();
    let first = sections.iter().find(|section| !matches!(section.name().as_deref(), Some("gd_scene" | "ext_resource"))).map_or(0, |section| span(section).start);
    let place = |range: Range<usize>| if range.start >= first { range.start + shift..range.end + shift } else { range };
    let mut text = declared;
    let mut edits: Vec<(Range<usize>, String)> = gone.into_iter().map(|range| (place(range), String::new())).collect();
    let unique = lines(&root, &|key| key == "unique_name_in_owner");
    let block = std::iter::once(format!("{instance} instance=ExtResource(\"{id}\")]")).chain(unique).chain(placed).collect::<Vec<_>>().join(newline);
    let range = place(span(&root));
    let end = range.start + text[range.clone()].trim_end().len();
    edits.push((range.start..end, block));
    edits.sort_unstable_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, block) in edits {
        if block.is_empty() {
            text = without(text, vec![range]);
        } else {
            text.replace_range(range, &block);
        }
    }
    if added {
        text = place_external(text, &id)?;
    }
    Ok(Branch { file: new, scene: checked(drop_unused(text, &old))?, dropped })
}

/// The section of a node as the root of its own scene, and the lines of its
/// place, which go to the instance.
fn new_root(source: &str, section: &Section) -> Result<(String, Vec<String>), String> {
    let mut block = source[span(section)].trim_end().to_owned();
    for field in ["parent", "owner", "index"] {
        block = header_field(&block, field, None, &[])?;
    }
    let mut placed = Vec::new();
    let mut gone = Vec::new();
    let made = sections_of(&block);
    let made = made.first().ok_or(UNSAFE)?;
    let mut edits = Vec::new();
    for entry in made.properties() {
        let line = entry.syntax().text().to_string().trim().to_owned();
        match entry.key().as_str() {
            "unique_name_in_owner" => gone.push(span(&entry)),
            "position" => {
                placed.push(line);
                gone.push(span(&entry));
            }
            "transform" => {
                let value = entry.value().ok_or("Valeur illisible.")?;
                let text = value.syntax().text().to_string();
                let Some(inner) = text.trim().strip_prefix("Transform3D(").and_then(|inner| inner.strip_suffix(')')) else { continue };
                let numbers: Vec<&str> = inner.split(',').map(str::trim).collect();
                if numbers.len() != 12 {
                    return Err("La transformation de ce nœud est illisible.".into());
                }
                if numbers[9..].iter().all(|number| number.parse() == Ok(0.)) {
                    continue;
                }
                placed.push(line);
                if numbers[..9].join(", ") == "1, 0, 0, 0, 1, 0, 0, 0, 1" {
                    gone.push(span(&entry));
                } else {
                    edits.push((span(&value), format!("Transform3D({}, 0, 0, 0)", numbers[..9].join(", "))));
                }
            }
            _ => {}
        }
    }
    edits.extend(gone.into_iter().map(|range| {
        // With its whole line.
        let start = block[..range.start].rfind('\n').unwrap_or(range.start);
        (start..range.end, String::new())
    }));
    edits.sort_unstable_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, text) in edits {
        block.replace_range(range, &text);
    }
    Ok((block, placed))
}

/// Connections in a row have no blank line between them, nor have the open instances.
fn tight(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut last = "";
    let mut blank = String::new();
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() {
            blank += line;
            continue;
        }
        let kind = ["[connection ", "[editable "].into_iter().find(|kind| line.starts_with(kind)).unwrap_or_default();
        if kind.is_empty() || kind != last {
            output += &blank;
        }
        blank.clear();
        output += line;
        last = kind;
    }
    output
}

/// The scene with the node `path` as its root, and the former root as its last
/// child. Paths between nodes follow, those of the animations included.
pub(super) fn make_root(source: &str, path: &str, live_paths: &[String]) -> Result<(String, String), String> {
    if path == "." {
        return Err("Ce nœud est déjà la racine.".into());
    }
    let sections = sections_of(source);
    let node = find_scene_node(source, path)?;
    if is_instance(&node) {
        return Err("Une scène instanciée ne peut pas devenir la racine.".into());
    }
    if !is_local_section(&node) {
        return Err("Ce nœud est hérité ou vient d’une scène instanciée.".into());
    }
    let first = sections.iter().find(|section| named(section, "node")).ok_or(UNSAFE)?;
    if !is_local_section(first) {
        return Err("Une scène héritée garde sa racine.".into());
    }
    let former = first.field_str("name").ok_or(UNSAFE)?;
    let taken: HashSet<&str> = live_paths.iter().map(String::as_str).collect();
    let free = |name: &str| !taken.contains(join_path(path, name).as_str());
    let former = std::iter::once(former.clone()).chain((2..).map(|number| format!("{former}{number}"))).find(|name| free(name)).ok_or(UNSAFE)?;
    let moved = |node: &str| {
        if within(node, path) {
            match node[path.len()..].trim_start_matches('/') {
                "" => ".".to_owned(),
                rest => rest.to_owned(),
            }
        } else if node == "." {
            former.clone()
        } else {
            format!("{former}/{node}")
        }
    };
    let rewrite = |origin: &str, path: &str| -> Option<String> {
        let target = resolve_scene_path(origin, path)?;
        let (from, to) = (moved(origin), moved(&target));
        (resolve_scene_path(&from, path).as_ref() != Some(&to)).then(|| relative_path(&from, &to, path.find(':').map_or("", |at| &path[at..])))
    };
    let tracks = track_roots(&sections)?;

    let (mut before, mut own, mut others, mut after) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for section in &sections {
        let mut edits = Vec::new();
        let origin = scene_node_path(section);
        let root = origin.clone().or_else(|| tracks.get(&section.field_str("id")?).cloned().filter(|_| named(section, "sub_resource")));
        if let Some(root) = root {
            for value in section.properties().filter_map(|entry| entry.value()) {
                visit_paths(&value, &mut |path, argument| {
                    if let Some(updated) = rewrite(&root, &path) {
                        edits.push((span(argument), serde_json::json!(updated).to_string()));
                    }
                });
            }
        }
        for field in ["owner", "from", "to", "path"] {
            if (named(section, "node") == (field == "owner")) && !named(section, "ext_resource") && !named(section, "sub_resource")
                && let Some(value) = section.field_str(field)
            {
                replace_string_field(section, field, &moved(&value), &mut edits);
            }
        }
        let Some(origin) = origin else {
            let block = copy_block(source, span(section), edits);
            if own.is_empty() && others.is_empty() { &mut before } else { &mut after }.push(block);
            continue;
        };
        if !after.is_empty() {
            return Err(UNSAFE.into());
        }
        if origin != "." && origin != path {
            replace_string_field(section, "parent", split_path(&moved(&origin)).0, &mut edits);
        }
        let mut block = copy_block(source, span(section), edits);
        if origin == "." {
            block = header_field(&block, "name", Some(&serde_json::json!(former).to_string()), &[])?;
            block = header_field(&block, "parent", Some("\".\""), &["owner", "index", "unique_id", "node_paths", "groups", "instance_placeholder", "instance"])?;
        } else if origin == path {
            for field in ["parent", "owner", "index"] {
                block = header_field(&block, field, None, &[])?;
            }
            let made = sections_of(&block);
            // A root has no unique name in its own scene.
            if let Some(entry) = made[0].properties().find(|entry| entry.key() == "unique_name_in_owner") {
                let range = span(&entry);
                let start = block[..range.start].rfind('\n').unwrap_or(range.start);
                block.replace_range(start..range.end, "");
            }
        }
        if within(&origin, path) { &mut own } else { &mut others }.push(block);
    }
    let newline = newline(source);
    let all: Vec<String> = before.into_iter().chain(own).chain(others).chain(after).collect();
    let text = format!("{}{newline}", all.join(&newline.repeat(2)));
    // Files are declared on consecutive lines.
    let text = tight(&text);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut output = String::with_capacity(text.len());
    for (index, line) in lines.iter().enumerate() {
        let between = line.trim().is_empty() && index > 0 && lines[index - 1].starts_with("[ext_resource ") && lines.get(index + 1).is_some_and(|next| next.starts_with("[ext_resource "));
        if !between {
            output += line;
        }
    }
    let mut text = output;
    // Godot meets the resources in another order: that of the nodes now.
    let ids = |kind: &str, text: &str| -> Vec<String> { sections_of(text).iter().filter(|section| named(section, kind)).filter_map(|section| section.field_str("id")).collect() };
    for id in ids("ext_resource", &text) {
        text = place_external(text.clone(), &id).unwrap_or(text);
    }
    for id in ids("sub_resource", &text) {
        text = place_sub_resource(text, &id)?;
    }
    Ok((checked(text)?, former))
}

/// The node each animation starts its paths from, by the id of the animation.
pub(super) fn track_roots(sections: &[Section]) -> Result<HashMap<String, String>, String> {
    let mut roots: HashMap<String, String> = HashMap::new();
    for player in sections.iter().filter(|section| matches!(section.field_str("type").as_deref(), Some("AnimationPlayer" | "AnimationTree"))) {
        let Some(path) = scene_node_path(player) else { continue };
        let root = player.property("root_node").and_then(|value| value.node_path()).unwrap_or_else(|| "..".into());
        let Some(root) = resolve_scene_path(&path, &root) else { continue };
        let mut pending: Vec<(&str, String)> = player.properties().filter_map(|entry| entry.value()).flat_map(|value| references(&value.syntax().text().to_string())).collect();
        let mut seen = HashSet::new();
        while let Some((kind, id)) = pending.pop() {
            if kind != "SubResource" || !seen.insert(id.clone()) {
                continue;
            }
            let Some(section) = sections.iter().find(|section| named(section, "sub_resource") && section.field_str("id").as_ref() == Some(&id)) else { continue };
            if section.field_str("type").as_deref() == Some("Animation") {
                if roots.insert(id, root.clone()).is_some_and(|other| other != root) {
                    return Err("Une animation sert à plusieurs AnimationPlayer qui n’ont pas la même racine.".into());
                }
                continue;
            }
            pending.extend(section.properties().filter_map(|entry| entry.value()).flat_map(|value| references(&value.syntax().text().to_string())));
        }
    }
    Ok(roots)
}

fn set_unique(source: &str, paths: &[String], on: bool) -> Result<String, String> {
    const NAME: &str = "unique_name_in_owner";
    let mut taken: HashSet<String> =
        sections_of(source).iter().filter(|section| section.property(NAME).is_some_and(|value| value.as_bool() == Some(true))).filter_map(|section| section.field_str("name")).collect();
    let mut text = source.to_owned();
    for path in paths {
        let node = find_scene_node(&text, path)?;
        let current = node.properties().find(|entry| entry.key() == NAME);
        if current.is_some() == on {
            continue;
        }
        if let Some(entry) = current {
            let range = span(&entry);
            let start = text[..range.start].rfind('\n').unwrap_or(range.start);
            text.replace_range(start..range.end, "");
            continue;
        }
        let name = split_path(path).1;
        if !taken.insert(name.to_owned()) {
            return Err(format!("Un autre nœud de la scène a déjà le nom unique %{name}."));
        }
        // Godot writes it first.
        let end = span(&node.header().ok_or(UNSAFE)?).end;
        text.insert_str(end, &format!("{}{NAME} = true", newline(source)));
    }
    checked(text)
}

/// Gives several nodes other names, in one change. A name already taken gets a number.
pub(super) fn rename_all(source: &str, names: &[(String, String)], live_paths: &[String]) -> Result<Option<SceneChange>, String> {
    let mut text = source.to_owned();
    let mut live = live_paths.to_vec();
    let (mut before, mut after): (Vec<String>, Vec<String>) = Default::default();
    // Children first: the path of a parent is then still the one it was.
    let mut order: Vec<&(String, String)> = names.iter().collect();
    order.sort_by_key(|(path, _)| std::cmp::Reverse(path.matches('/').count()));
    for (path, name) in order {
        let (parent, old) = split_path(path);
        if old == name {
            continue;
        }
        let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
        let from = name[stem.len()..].parse::<u32>().map_or(2, |number| number.saturating_add(1));
        let free = std::iter::once(name.clone())
            .chain((from..).map(|number| format!("{stem}{number}")))
            .find(|name| name == old || !live.contains(&join_path(parent, name)))
            .ok_or("Aucun nom n’est libre.")?;
        let Some(change) = rename::plan(&text, path, &free, &live)? else { continue };
        text = change.text;
        let to = join_path(parent, &free);
        for live in &mut live {
            if within(live, path) {
                *live = format!("{to}{}", &live[path.len()..]);
            }
        }
        // A parent renamed after its children takes them along.
        for done in &mut after {
            if within(done, path) {
                *done = format!("{to}{}", &done[path.len()..]);
            }
        }
        before.push(path.clone());
        after.push(to);
    }
    Ok((!before.is_empty()).then_some(SceneChange { text, before, after, operation: SceneOperation::Rename, file: None }))
}

impl super::Document {
    pub(crate) fn change_types(&self, scene: &str, converted: &[Converted], selection: &[String]) -> Result<SceneChange, String> {
        let mut text = self.text.clone();
        for converted in converted {
            text = convert(&text, scene, converted)?;
        }
        Ok(SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Tree, file: None })
    }

    /// The text of the new scene, the change of this one, and the connections lost.
    pub(crate) fn save_branch(&self, path: &str, file: &str, uid: &str) -> Result<(String, SceneChange, usize), String> {
        let Branch { file, scene, dropped } = branch(&self.text, path, file, uid)?;
        let selection = vec![path.to_owned()];
        Ok((file, SceneChange { text: scene, before: selection.clone(), after: selection, operation: SceneOperation::Tree, file: None }, dropped))
    }

    pub(crate) fn make_root(&self, path: &str, live_paths: &[String]) -> Result<SceneChange, String> {
        let (text, _) = make_root(&self.text, path, live_paths)?;
        Ok(SceneChange { text, before: vec![path.to_owned()], after: vec![".".into()], operation: SceneOperation::Tree, file: None })
    }

    pub(crate) fn rename_all(&self, names: &[(String, String)], live_paths: &[String]) -> Result<Option<SceneChange>, String> {
        rename_all(&self.text, names, live_paths)
    }

    /// Lets scripts reach these nodes by `%Name`, or not anymore.
    pub(crate) fn set_unique(&self, paths: &[String], on: bool, selection: &[String]) -> Result<SceneChange, String> {
        let text = set_unique(&self.text, paths, on)?;
        Ok(SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation: SceneOperation::Tree, file: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"[gd_scene format=3]

[ext_resource type="Script" path="res://car.gd" id="1_car"]
[ext_resource type="Texture2D" path="res://car.png" id="2_png"]

[sub_resource type="Animation" id="Animation_go"]
tracks/0/path = NodePath("Car/Wheel:rotation")

[sub_resource type="AnimationLibrary" id="Library_a"]
_data = {
"go": SubResource("Animation_go")
}

[node name="Street" type="Node2D" unique_id=1]

[node name="Car" type="Node2D" parent="." unique_id=2 groups=["cars"]]
unique_name_in_owner = true
position = Vector2(10, 20)
rotation = 0.5
script = ExtResource("1_car")
target = NodePath("../Tree")

[node name="Wheel" type="Sprite2D" parent="Car" unique_id=3]
texture = ExtResource("2_png")
metadata/car = NodePath("..")

[node name="Tree" type="Node2D" parent="." unique_id=4]
metadata/wheel = NodePath("../Car/Wheel")

[node name="Player" type="AnimationPlayer" parent="." unique_id=5]
libraries/ = SubResource("Library_a")

[connection signal="ready" from="." to="Car/Wheel" method="hide"]
[connection signal="ready" from="Car" to="." method="show"]
[connection signal="ready" from="Car/Wheel" to="Car" method="show"]
"#;

    fn paths(text: &str) -> Vec<String> {
        sections_of(text).iter().filter_map(scene_node_path).collect()
    }

    #[test]
    fn a_class_changes_and_a_script_stays() {
        let donor = "[gd_scene format=3]\n\n[node name=\"Car\" type=\"CharacterBody2D\"]\nposition = Vector2(10, 20)\nrotation = 0.5\n";
        let converted = Converted { path: "Car".into(), donor: donor.into(), kept: vec!["target".into()], lost: vec!["ready".into()] };
        let text = convert(SCENE, "res://street.tscn", &converted).unwrap();
        assert!(text.contains("[node name=\"Car\" type=\"CharacterBody2D\" parent=\".\" unique_id=2 groups=[\"cars\"]]\nunique_name_in_owner = true\nposition = Vector2(10, 20)\nrotation = 0.5\nscript = ExtResource(\"1_car\")\ntarget = NodePath(\"../Tree\")\n\n[node"), "{text}");
        assert!(!text.contains("from=\"Car\" to=") && text.ends_with("[connection signal=\"ready\" from=\"Car/Wheel\" to=\"Car\" method=\"show\"]\n"), "{text}");
        let root = Converted { path: ".".into(), donor: "[gd_scene format=3]\n\n[node name=\"Street\" type=\"Control\"]\n".into(), ..Default::default() };
        assert!(convert(SCENE, "res://street.tscn", &root).unwrap().contains("[node name=\"Street\" type=\"Control\" unique_id=1]\n\n[node name=\"Car\""));
    }

    #[test]
    fn a_branch_becomes_a_scene() {
        let Branch { file, scene, dropped } = branch(SCENE, "Car", "res://car.tscn", "uid://car").unwrap();
        assert_eq!(
            file,
            "[gd_scene format=3 uid=\"uid://car\"]\n\n[ext_resource type=\"Script\" path=\"res://car.gd\" id=\"ID1\"]\n[ext_resource type=\"Texture2D\" path=\"res://car.png\" id=\"ID2\"]\n\n[node name=\"Car\" type=\"Node2D\" unique_id=2 groups=[\"cars\"]]\nrotation = 0.5\nscript = ExtResource(\"ID1\")\ntarget = NodePath(\"../Tree\")\n\n[node name=\"Wheel\" type=\"Sprite2D\" parent=\".\" unique_id=3]\ntexture = ExtResource(\"ID2\")\nmetadata/car = NodePath(\"..\")\n\n[connection signal=\"ready\" from=\"Wheel\" to=\".\" method=\"show\"]\n"
                .replace("ID1", &sections_of(&file)[1].field_str("id").unwrap())
                .replace("ID2", &sections_of(&file)[2].field_str("id").unwrap())
        );
        assert_eq!((paths(&scene), dropped), (vec![".".into(), "Car".into(), "Tree".into(), "Player".into()], 1));
        assert!(scene.contains("[ext_resource type=\"PackedScene\" uid=\"uid://car\" path=\"res://car.tscn\" id=\"") && !scene.contains("car.gd") && !scene.contains("car.png"), "{scene}");
        assert!(scene.contains(" parent=\".\" unique_id=2 instance=ExtResource(\"") && scene.contains("\")]\nunique_name_in_owner = true\nposition = Vector2(10, 20)\n\n[node name=\"Tree\""), "{scene}");
        assert!(scene.ends_with("libraries/ = SubResource(\"Library_a\")\n\n[connection signal=\"ready\" from=\"Car\" to=\".\" method=\"show\"]\n"), "{scene}");
        assert!(branch(SCENE, ".", "res://a.tscn", "uid://a").is_err());
    }

    #[test]
    fn a_branch_in_space_leaves_its_place_to_the_instance() {
        let scene = |line: &str| format!("[gd_scene format=3]\n\n[node name=\"A\" type=\"Node3D\"]\n\n[node name=\"B\" type=\"Node3D\" parent=\".\"]\n{line}");
        let moved = "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 4, 0, 0)\n";
        let result = branch(&scene(moved), "B", "res://b.tscn", "uid://b").unwrap();
        assert!(result.file.ends_with("[node name=\"B\" type=\"Node3D\"]\n") && result.scene.ends_with(moved), "{result:?}");
        let turned = "transform = Transform3D(0, 0, 1, 0, 1, 0, -1, 0, 0, 4, 0, 0)\n";
        let result = branch(&scene(turned), "B", "res://b.tscn", "uid://b").unwrap();
        assert!(result.file.ends_with(&turned.replace("4, 0, 0)", "0, 0, 0)")) && result.scene.ends_with(turned), "{result:?}");
    }

    #[test]
    fn another_node_becomes_the_root() {
        let (text, former) = make_root(SCENE, "Car", &[]).unwrap();
        assert_eq!((paths(&text), former.as_str()), (["." , "Wheel", "Street", "Street/Tree", "Street/Player"].map(String::from).to_vec(), "Street"));
        for line in [
            "[node name=\"Car\" type=\"Node2D\" unique_id=2 groups=[\"cars\"]]\nposition = Vector2(10, 20)",
            "target = NodePath(\"Street/Tree\")",
            "metadata/car = NodePath(\"..\")",
            "[node name=\"Street\" type=\"Node2D\" parent=\".\" unique_id=1]\n",
            "metadata/wheel = NodePath(\"../../Wheel\")",
            "tracks/0/path = NodePath(\"../Wheel:rotation\")",
            "[connection signal=\"ready\" from=\"Street\" to=\"Wheel\" method=\"hide\"]\n[connection signal=\"ready\" from=\".\" to=\"Street\" method=\"show\"]\n[connection signal=\"ready\" from=\"Wheel\" to=\".\" method=\"show\"]\n",
        ] {
            assert!(text.contains(line), "{line} is not in {text}");
        }
        assert!(text.starts_with("[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://car.gd\" id=\"1_car\"]\n[ext_resource type=\"Texture2D\" path=\"res://car.png\" id=\"2_png\"]\n\n[sub_resource"), "{text}");
    }

    #[test]
    fn a_unique_name_is_written_first_and_only_once() {
        let on = set_unique(SCENE, &["Tree".into()], true).unwrap();
        assert!(on.contains("unique_id=4]\nunique_name_in_owner = true\nmetadata/wheel"), "{on}");
        assert_eq!(set_unique(&on, &["Tree".into()], false).unwrap(), SCENE);
        let twin = SCENE.replace("name=\"Tree\"", "name=\"Car\" ").replace("parent=\".\" unique_id=4", "parent=\"Car\" unique_id=4");
        assert!(set_unique(&twin, &["Car/Car".into()], true).unwrap_err().contains("%Car"));
    }

    #[test]
    fn several_nodes_take_other_names_at_once() {
        let live: Vec<String> = paths(SCENE);
        let names = [("Car", "Truck"), ("Car/Wheel", "Tire"), ("Tree", "Truck")].map(|(path, name)| (path.to_owned(), name.to_owned()));
        let change = rename_all(SCENE, &names, &live).unwrap().unwrap();
        assert_eq!(paths(&change.text), [".", "Truck", "Truck/Tire", "Truck2", "Player"]);
        assert!(change.text.contains("NodePath(\"../Truck/Tire\")"), "{}", change.text);
        assert!(rename_all(SCENE, &[("Tree".into(), "Tree".into())], &live).unwrap().is_none());
    }
}
