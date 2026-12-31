//! Editor queries over the current buffer and the project's script index.

use std::collections::HashSet;
use std::ops::Range;

use gdsyntax::SyntaxKind::*;
use gdsyntax::lexer::{is_identifier_continue, is_identifier_start};

use crate::ast::{Kind, LocalKind, MemberKind, NodeId, TextSize};
use crate::engine::{Engine, Method, engine_for};
use crate::project::Project;
use crate::rename::{self, Symbol};
use crate::script::ParsedScript;
use crate::types::{DataType, TypeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Local,
    Member,
    Method,
    Signal,
    Constant,
    Class,
    Function,
    Keyword,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub name: String,
    pub kind: CompletionKind,
    /// Parameter names from the script or engine API when available.
    /// An empty list means no fixed parameters. See also `variadic`.
    pub arguments: Option<Vec<String>>,
    pub variadic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// UTF-8 bytes from the start of the identifier to the cursor.
    pub prefix: Range<usize>,
    /// UTF-8 bytes of the whole identifier, including a suffix after the cursor.
    pub replace: Range<usize>,
    /// Prefix matches in scope order, with duplicate names removed.
    pub items: Vec<CompletionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The script or scene's `res://` path.
    pub path: String,
    /// UTF-8 bytes of the declared name, or `0..0` for an autoload's file.
    pub range: Range<usize>,
}

/// Complete at a UTF-8 byte offset in `source`, the current text at `path`.
/// Returns `None` if the cursor is invalid or inside a comment or string.
pub fn complete(project: &Project, path: &str, source: &str, offset: usize) -> Option<Completion> {
    let before = source.get(..offset)?;
    let start = before
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_identifier_continue(c))
        .last()
        .map_or(offset, |(i, _)| i);
    let prefix = &source[start..offset];
    if prefix.starts_with(|c| !is_identifier_start(c)) {
        return None;
    }
    let end = offset
        + source[offset..]
            .find(|c| !is_identifier_continue(c))
            .unwrap_or(source.len() - offset);
    let syntax = gdsyntax::parse(source);
    if inside_text(&syntax, offset) {
        return None;
    }
    let script = project.analyze_for_editor(&syntax, path);
    let engine = engine_for(project.godot_version());
    let mut items = Vec::new();
    let before_word = source[..start].trim_end_matches([' ', '\t']);
    if let Some(dot) = before_word
        .len()
        .checked_sub(1)
        .filter(|&i| source.as_bytes()[i] == b'.')
    {
        if let Some(datatype) = receiver_type(&script, dot, start) {
            add_members(project, &script, engine, datatype, false, &mut items);
        } else if let Some(base) = super_base(&script, &syntax, dot) {
            add_members(project, &script, engine, base, true, &mut items);
            items.retain(|item| item.kind == CompletionKind::Method);
        }
    } else {
        add_in_scope(project, &script, engine, source, start..offset, &mut items);
        add_globals(project, &script, engine, &mut items);
    }
    let mut seen = HashSet::new();
    items.retain(|item| item.name.starts_with(prefix) && seen.insert(item.name.clone()));
    Some(Completion {
        prefix: start..offset,
        replace: start..end,
        items,
    })
}

fn inside_text(syntax: &gdsyntax::SyntaxTree, offset: usize) -> bool {
    let Ok(at) = TextSize::try_from(offset) else {
        return true;
    };
    syntax.root().token_at_offset(at).any(|token| {
        let span = token.text_range();
        if at <= span.start() {
            return false;
        }
        match token.kind() {
            COMMENT | DOC_COMMENT => true,
            STRING | STRING_NAME | NODE_PATH => at < span.end(),
            ERROR_TOKEN => token
                .text()
                .trim_start_matches(['r', '&', '^'])
                .starts_with(['\'', '"']),
            _ => false,
        }
    })
}

/// The receiver of the attribute the parser recovered, including a bare period.
fn receiver_type(script: &ParsedScript, dot: usize, start: usize) -> Option<&DataType> {
    script.tree.nodes.iter().find_map(|node| {
        let Kind::Subscript {
            base: Some(base),
            index,
            is_attribute: true,
        } = node.kind
        else {
            return None;
        };
        let matches = match index {
            Some(id) => usize::from(script.tree[id].span.start()) == start,
            None => usize::from(node.span.end()) == dot + 1,
        };
        matches.then(|| &script.tree[base].datatype)
    })
}

/// A named `super` call is a call node, not an attribute node.
fn super_base<'a>(
    script: &'a ParsedScript,
    syntax: &gdsyntax::SyntaxTree,
    dot: usize,
) -> Option<&'a DataType> {
    let at = TextSize::try_from(dot).ok()?;
    let period = syntax
        .root()
        .token_at_offset(at)
        .find(|token| token.kind() == PERIOD)?;
    let call = period.parent().filter(|node| node.kind() == CALL)?;
    if !call
        .children_with_tokens()
        .any(|element| element.kind() == SUPER_KW)
    {
        return None;
    }
    let inside_function = script
        .tree
        .nodes
        .iter()
        .any(|node| matches!(node.kind, Kind::Function(_)) && node.span.contains(at));
    if !inside_function {
        return None;
    }
    let class = enclosing_class(script, |node| node.span.contains(at))?;
    Some(&script.tree.class(class).base_type)
}

fn enclosing_class(
    script: &ParsedScript,
    inside: impl Fn(&crate::ast::Node) -> bool,
) -> Option<NodeId> {
    script
        .tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node.kind, Kind::Class(_)) && inside(node))
        .min_by_key(|(_, node)| node.span.len())
        .map(|(i, _)| NodeId(i as u32))
        .or(script.head)
}

fn item(name: &str, kind: CompletionKind) -> CompletionItem {
    CompletionItem {
        name: name.into(),
        kind,
        arguments: None,
        variadic: false,
    }
}

fn add_names<'a>(
    items: &mut Vec<CompletionItem>,
    kind: CompletionKind,
    names: impl IntoIterator<Item = &'a str>,
) {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_unstable();
    items.extend(names.into_iter().map(|name| item(name, kind)));
}

fn add_methods(
    items: &mut Vec<CompletionItem>,
    kind: CompletionKind,
    methods: &std::collections::HashMap<String, Method>,
    static_only: bool,
) {
    let mut methods: Vec<_> = methods.iter().collect();
    methods.sort_unstable_by_key(|(name, _)| *name);
    for (name, method) in methods {
        if !static_only || method.is_static {
            items.push(CompletionItem {
                arguments: (method.arg_names.len() == method.args.len())
                    .then(|| method.arg_names.clone()),
                variadic: method.is_vararg,
                ..item(name, kind)
            });
        }
    }
}

fn add_in_scope(
    project: &Project,
    script: &ParsedScript,
    engine: &Engine,
    source: &str,
    prefix: Range<usize>,
    items: &mut Vec<CompletionItem>,
) {
    let offset = prefix.end;
    let at = TextSize::try_from(prefix.start).unwrap();
    let line = source[..offset].rsplit('\n').next().unwrap();
    // Blank lines are trivia. Use the indentation at the cursor to
    // distinguish adjacent scopes until the parser sees a statement.
    let blank_column = line
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t'))
        .then_some(line.len() as i32 + 1);
    let enclosing = |node: &crate::ast::Node| {
        node.span.contains(at)
            || (offset == source.len()
                && prefix.is_empty()
                && at == node.span.end()
                && !node.span.is_empty())
    };
    let mut suite = script
        .tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            matches!(node.kind, Kind::Suite(_))
                && enclosing(node)
                && blank_column.is_none_or(|column| column >= node.start_column)
        })
        .min_by_key(|(_, node)| node.span.len())
        .map(|(i, _)| NodeId(i as u32));
    let static_only = suite
        .and_then(|id| script.tree.suite(id).parent_function)
        .is_some_and(|id| script.tree.function(id).is_static);
    while let Some(id) = suite {
        let scope = script.tree.suite(id);
        for local in &scope.locals {
            let declaration = &script.tree[local.node];
            if matches!(
                local.kind,
                LocalKind::Parameter | LocalKind::ForVariable | LocalKind::PatternBind
            ) || (declaration.span.start() < at && declaration.span.end() <= at)
            {
                items.push(item(&local.name, CompletionKind::Local));
            }
        }
        suite = scope.parent_block;
    }
    let mut class = enclosing_class(script, enclosing);
    while let Some(id) = class {
        let datatype = &script.tree[id].datatype;
        if datatype.is_set() {
            add_members(project, script, engine, datatype, !static_only, items);
        } else {
            add_script_members(script, id, static_only, items);
        }
        class = script.tree.class(id).outer;
    }
}

fn add_script_members(
    script: &ParsedScript,
    class: NodeId,
    static_only: bool,
    items: &mut Vec<CompletionItem>,
) {
    use CompletionKind::*;
    for member in &script.tree.class(class).members {
        let kind = match member.kind {
            MemberKind::Class => Class,
            MemberKind::Constant | MemberKind::Enum | MemberKind::EnumValue => Constant,
            MemberKind::Function => Method,
            MemberKind::Signal if !static_only => Signal,
            MemberKind::Variable
                if !static_only
                    || matches!(
                        script.tree[member.node].kind,
                        Kind::Variable {
                            is_static: true,
                            ..
                        }
                    ) =>
            {
                Member
            }
            _ => continue,
        };
        let mut entry = item(&member.name, kind);
        if kind == Method {
            let function = script.tree.function(member.node);
            if static_only && !function.is_static {
                continue;
            }
            entry.arguments = (!function.broken_signature).then(|| {
                function
                    .parameters
                    .iter()
                    .filter_map(|&node| rename::declaration_name(script, node))
                    .map(|id| script.tree.name_of(id))
                    .collect()
            });
            entry.variadic = function.rest_parameter.is_some();
        }
        items.push(entry);
    }
}

fn add_members(
    project: &Project,
    script: &ParsedScript,
    engine: &Engine,
    datatype: &DataType,
    as_instance: bool,
    items: &mut Vec<CompletionItem>,
) {
    use CompletionKind::*;
    let static_only = datatype.is_meta_type
        && !as_instance
        && !(datatype.kind == TypeKind::Native
            && engine.singletons.contains(&datatype.native_type));
    let mut datatype = datatype.clone();
    let mut seen = HashSet::new();
    loop {
        match datatype.kind {
            TypeKind::Class | TypeKind::Script => {
                let external;
                let owner = if datatype.script_path == script.script_path {
                    script
                } else if let Some(found) = project.analyzed(&datatype.script_path) {
                    external = found;
                    &external
                } else {
                    break;
                };
                let class = if datatype.kind == TypeKind::Class {
                    datatype.class_type
                } else {
                    owner.head
                };
                let Some(class) = class.filter(|&id| {
                    matches!(
                        owner.tree.nodes.get(id.0 as usize).map(|node| &node.kind),
                        Some(Kind::Class(_))
                    )
                }) else {
                    break;
                };
                if !seen.insert((owner.script_path.clone(), class)) {
                    break;
                }
                add_script_members(owner, class, static_only, items);
                datatype = owner.tree.class(class).base_type.clone();
            }
            TypeKind::Native => {
                let mut name = datatype.native_type.as_str();
                while let Some(class) = engine.classes.get(name) {
                    if !seen.insert((name.to_owned(), NodeId(0))) {
                        break;
                    }
                    add_methods(items, Method, &class.methods, static_only);
                    if !static_only {
                        add_names(items, Member, class.properties.keys().map(String::as_str));
                        add_names(items, Signal, class.signals.iter().map(String::as_str));
                    }
                    add_names(
                        items,
                        Constant,
                        class
                            .constants
                            .keys()
                            .chain(&class.enums)
                            .chain(&class.enum_values)
                            .map(String::as_str),
                    );
                    name = &class.inherits;
                }
                break;
            }
            TypeKind::Builtin => {
                if let Some(builtin) = engine.builtins.get(datatype.builtin_type.name()) {
                    add_methods(items, Method, &builtin.methods, static_only);
                    if !static_only {
                        add_names(items, Member, builtin.members.keys().map(String::as_str));
                    }
                    add_names(
                        items,
                        Constant,
                        builtin
                            .constants
                            .keys()
                            .chain(&builtin.enums)
                            .chain(
                                builtin
                                    .enum_members
                                    .values()
                                    .flatten()
                                    .map(|(name, _)| name),
                            )
                            .map(String::as_str),
                    );
                }
                break;
            }
            TypeKind::Enum if datatype.is_meta_type => {
                add_names(
                    items,
                    Constant,
                    datatype.enum_values.iter().map(|(name, _)| name.as_str()),
                );
                break;
            }
            _ => break,
        }
    }
}

fn add_globals(
    project: &Project,
    script: &ParsedScript,
    engine: &Engine,
    items: &mut Vec<CompletionItem>,
) {
    use CompletionKind::*;
    let mut classes = project.class_names();
    classes.retain(|name| project.class_path(name) != Some(&script.script_path));
    if let Some(name) = script.head.and_then(|id| script.tree.class(id).identifier) {
        classes.insert(script.tree.name_of(name));
    }
    add_names(
        items,
        Class,
        engine
            .classes
            .keys()
            .chain(engine.builtins.keys())
            .chain(&classes)
            .map(String::as_str),
    );
    add_names(items, Member, project.singleton_names());
    add_names(
        items,
        Constant,
        engine
            .global_enum_values
            .keys()
            .chain(&engine.global_enums)
            .map(String::as_str),
    );
    add_names(items, Constant, ["INF", "NAN", "PI", "TAU"]);
    add_methods(items, Function, &engine.utility_functions, false);
    add_names(
        items,
        Function,
        crate::analyzer::GDSCRIPT_FUNCTIONS
            .iter()
            .map(|&(name, _)| name),
    );
    add_names(
        items,
        Keyword,
        crate::confusable::KEYWORDS
            .iter()
            .copied()
            .chain(["true", "false", "null"]),
    );
}

/// Find the declaration of a name at a UTF-8 byte offset in the current text.
/// Other files are read from the project, including any registered buffers.
pub fn definition(
    project: &Project,
    path: &str,
    source: &str,
    offset: usize,
) -> Option<Definition> {
    source.get(..offset)?;
    let syntax = gdsyntax::parse(source);
    if inside_text(&syntax, offset) {
        return None;
    }
    let script = project.analyze_for_editor(&syntax, path);
    if let Some(at) = rename::identifier_at(&script, offset) {
        if let Ok(symbol) = rename::symbol_at(&script, at) {
            return match symbol {
                Symbol::Local(declaration) => definition_of(&script, declaration),
                Symbol::Member(owner, declaration) => {
                    member_definition(project, &script, &owner, declaration)
                }
            };
        }
        if let Some((_, owner, autoload)) = script.project_name_refs.iter().find(|r| r.0 == at) {
            if *autoload {
                return project.exists(owner).then(|| Definition {
                    path: owner.clone(),
                    range: 0..0,
                });
            }
            if owner == path {
                return definition_of(&script, script.head?);
            }
            let target = project.analyzed(owner)?;
            return definition_of(&target, target.head?);
        }
        if script.tree.nodes.iter().any(|node| {
            matches!(
                &node.kind,
                Kind::Class(class) if class.identifier == Some(at)
            )
        }) {
            return definition_of(&script, at);
        }
    }

    // Bare calls have no identifier node in the lowered tree.
    let reference = script.member_refs.iter().find(|reference| {
        let node = &script.tree[reference.at];
        let Kind::Call {
            callee: None,
            function_name,
            is_super,
            ..
        } = &node.kind
        else {
            return false;
        };
        let start = usize::from(node.span.start());
        let name = if *is_super { "super" } else { function_name };
        start <= offset
            && offset <= start + name.len()
            && source.get(start..start + name.len()) == Some(name)
    })?;
    member_definition(project, &script, &reference.script, reference.declaration)
}

fn member_definition(
    project: &Project,
    script: &ParsedScript,
    owner: &str,
    id: NodeId,
) -> Option<Definition> {
    if owner == script.script_path {
        definition_of(script, id)
    } else {
        definition_of(project.analyzed(owner)?.as_ref(), id)
    }
}

fn definition_of(script: &ParsedScript, id: NodeId) -> Option<Definition> {
    let node = script.tree.nodes.get(id.0 as usize)?;
    let name = match &node.kind {
        Kind::Class(class) => class.identifier,
        Kind::Enum { identifier, .. } => *identifier,
        _ => rename::declaration_name(script, id),
    }?;
    let span = script.tree[name].span;
    Some(Definition {
        path: script.script_path.clone(),
        range: usize::from(span.start())..usize::from(span.end()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "res://main.gd";

    fn completion(project: &Project, source: &str) -> Completion {
        let at = source.find('|').unwrap();
        complete(project, MAIN, &source.replacen('|', "", 1), at).unwrap()
    }

    fn names(found: &Completion) -> Vec<&str> {
        found.items.iter().map(|item| item.name.as_str()).collect()
    }

    #[test]
    fn completes_native_and_builtin_receivers_during_typing() {
        let project = Project::new();
        let source = "extends Node3D\nfunc f(light: DirectionalLight3D, v: Vector3):\n";
        for (code, expected) in [
            ("light.light_en|", "light_energy"),
            ("light.|", "light_energy"),
            ("(light).|\n\tpass", "light_energy"),
            ("v.norm|", "normalized"),
            ("print(v.|)", "normalized"),
            ("var result = v.|", "normalized"),
            ("global_pos|", "global_position"),
            ("Image.create_e|", "create_empty"),
            ("Node.ProcessMode.PROCESS_MODE_INH|", "PROCESS_MODE_INHERIT"),
            ("Vector3.AXIS_|", "AXIS_X"),
            ("light.fre|", "free"),
            ("pri|", "print"),
        ] {
            let buffer = format!("{source}\t{code}");
            let found = completion(&project, &buffer);
            assert!(names(&found).contains(&expected), "{code}: {found:?}");
        }
        let found = completion(&project, &format!("{source}\tNode3D.|"));
        let names = names(&found);
        assert!(names.contains(&"RotationEditMode"), "{names:?}");
        assert!(!names.contains(&"global_position"));
        assert!(!names.contains(&"look_at"));
    }

    #[test]
    fn internal_members_are_not_suggested() {
        let source = "extends Control\nfunc f(c: Curve):\n";
        for code in ["_set_pos|", "self._|", "c._|"] {
            let found = completion(&Project::new(), &format!("{source}\t{code}"));
            for internal in ["_set_position", "_data", "_notification"] {
                assert!(!names(&found).contains(&internal), "{code}: {internal}");
            }
        }
    }

    #[test]
    fn completes_engine_parameter_names_for_every_version() {
        use crate::engine::GodotVersion;

        for version in [GodotVersion::V4_6, GodotVersion::V4_7, GodotVersion::V4_8] {
            let mut project = Project::new();
            project.set_godot_version(version);
            for (expression, name, args) in [
                (
                    "node.add_ch|",
                    "add_child",
                    &["node", "force_readable_name", "internal"][..],
                ),
                ("vector.ler|", "lerp", &["to", "weight"][..]),
                ("is_instance_val|", "is_instance_valid", &["instance"][..]),
                ("vector.norma|", "normalized", &[][..]),
            ] {
                let source = format!("func f(node: Node, vector: Vector3):\n\t{expression}");
                let result = completion(&project, &source);
                let found = result.items.iter().find(|item| item.name == name).unwrap();
                assert_eq!(
                    found.arguments.as_ref().unwrap(),
                    args,
                    "{version:?} {name}"
                );
            }
        }
    }

    #[test]
    fn completes_locals_in_their_lexical_scope() {
        let project = Project::new();
        let source = "var speed_member = 1\nfunc f(speed_param):\n\tvar speed_local = 2\n\tif true:\n\t\tvar speed_inner = 3\n\t\tspeed_|\n\tspeed_\n\tvar speed_later = 4\n";
        assert_eq!(
            names(&completion(&project, source)),
            ["speed_inner", "speed_param", "speed_local", "speed_member"]
        );
        let source = source
            .replace("speed_|", "speed_local")
            .replace("\n\tspeed_\n", "\n\tspeed_|\n");
        assert_eq!(
            names(&completion(&project, &source)),
            ["speed_param", "speed_local", "speed_member"]
        );
        let found = completion(&project, "func f(hello):\n\tvar there = 1\n\t|");
        assert!(names(&found).contains(&"there"));
        // At the end of a buffer without a final line break, a block that
        // closed before the typed word does not hold it.
        let source =
            "func f():\n\tif true:\n\t\tvar speed_inner = 3\n\tvar speed_outer = 4\n\tspeed_|";
        assert_eq!(names(&completion(&project, source)), ["speed_outer"]);
        let source = "func f():\n\tif true:\n\t\tvar speed_inner = 3\n\tspeed_|";
        assert!(!names(&completion(&project, source)).contains(&"speed_inner"));
    }

    #[test]
    fn completes_loop_match_and_lambda_bindings() {
        let project = Project::new();
        let source = "func f():\n\tfor iter_value in [1]:\n\t\tmatch iter_value:\n\t\t\tvar bound_value when bou|:\n\t\t\t\tpass\n";
        assert_eq!(names(&completion(&project, source)), ["bound_value"]);
        let source =
            "func f():\n\tvar outer_value = 1\n\tvar callback = func(inner_value):\n\t\tprint(|)\n";
        let found = completion(&project, source);
        assert!(names(&found).starts_with(&["inner_value", "outer_value"]));
        assert!(!names(&found).contains(&"callback"));

        let source = "func f():\n\tfor iter_value in [1]:\n\t\titer_|\n";
        assert_eq!(names(&completion(&project, source)), ["iter_value"]);
        let source = "func f():\n\tvar scoped_local = 1\n|";
        assert!(!names(&completion(&project, source)).contains(&"scoped_local"));
    }

    #[test]
    fn recovers_during_typing_across_expression_forms() {
        let project = scripts();
        let source = "extends Base\nfunc f(child: Child):\n\tvar callback = func(x: int):\n\t\treturn [x + 1, child.health] if x > 0 else []\n\tvar value = {name = callback.call(42)}\n\tprint(value[\"name\"], Child.State.IDLE, (child as Base).health)\n";
        for (offset, _) in source.char_indices() {
            complete(&project, MAIN, &source[..offset], offset);
        }
    }

    #[test]
    fn skips_strings_and_comments_and_replaces_the_whole_word() {
        for source in [
            "# pri",
            "## pri",
            "var s = \"pri",
            "var s = r\"pri",
            "var s = &\"pri",
            "var s = \"\"\"\npri",
        ] {
            assert!(
                complete(&Project::new(), MAIN, source, source.len()).is_none(),
                "{source}"
            );
        }
        let source = "var s = \"\"\"\npri\n\"\"\"";
        assert!(
            complete(
                &Project::new(),
                MAIN,
                source,
                source.find("pri").unwrap() + 2
            )
            .is_none()
        );
        let source = "func f():\n\tprint(pri|nt)";
        let found = completion(&Project::new(), source);
        let text = source.replace('|', "");
        assert_eq!(&text[found.prefix], "pri");
        assert_eq!(&text[found.replace], "print");
    }

    fn scripts() -> Project {
        let mut project = Project::new();
        project.add_script("res://base.gd", "class_name Base\nextends Node3D\nvar health = 1\nenum State { IDLE, RUN }\nfunc hit(amount: int):\n\tpass\nstatic func make():\n\tpass\n");
        project.add_script("res://child.gd", "class_name Child\nextends Base\n");
        project.add_autoload("Game", "res://child.gd");
        project
    }

    #[test]
    fn completes_scripts_bases_enums_and_globals() {
        let project = scripts();
        for (code, expected) in [
            ("child.hea|", "health"),
            ("Game.hea|", "health"),
            ("child.global_pos|", "global_position"),
            ("Child.ma|", "make"),
            ("Child.State.|", "IDLE"),
            ("Chi|", "Child"),
            ("Ga|", "Game"),
        ] {
            let source = format!("func f(child: Child):\n\t{code}");
            assert!(
                names(&completion(&project, &source)).contains(&expected),
                "{code}"
            );
        }
        assert!(!names(&completion(&project, "func f():\n\tChild.|")).contains(&"hit"));
        let found = completion(&project, "func f(child: Child):\n\tchild.hi|");
        assert_eq!(
            found.items[0].arguments.as_deref(),
            Some(["amount".to_string()].as_slice())
        );
    }

    #[test]
    fn completes_only_parent_methods_on_super_calls() {
        let project = scripts();
        for code in ["super.|", "super.hi|"] {
            let buffer = format!("extends Child\nfunc here():\n\t{code}");
            let found = completion(&project, &buffer);
            assert!(names(&found).contains(&"hit"), "{code}: {found:?}");
            assert!(
                found
                    .items
                    .iter()
                    .all(|item| item.kind == CompletionKind::Method)
            );
            assert!(!names(&found).contains(&"here"));
        }
    }

    #[test]
    fn defines_explicit_and_implicit_super_calls() {
        let project = scripts();
        let source =
            "extends Child\nfunc hit(amount: int):\n\tsuper(amount)\n\tsuper.hit(amount)\n";
        for query in ["super(amount)", "hit(amount)"] {
            let at = source.find(query).unwrap();
            let found = definition(&project, MAIN, source, at).unwrap();
            assert_eq!(found.path, "res://base.gd");
            assert_eq!(&project.source(&found.path).unwrap()[found.range], "hit");
        }
    }

    #[test]
    fn defines_symbols_from_unsaved_text() {
        let project = scripts();
        let source = "extends Base\nfunc f(child: Child):\n\tvar nearby = child.health\n\thit(nearby)\n\tprint(Game, child, health)\n";
        for (word, path, declared) in [
            ("nearby)", MAIN, "nearby"),
            ("child.health", MAIN, "child"),
            ("health\n", "res://base.gd", "health"),
            ("health)", "res://base.gd", "health"),
            ("hit(", "res://base.gd", "hit"),
            ("Child", "res://child.gd", "Child"),
            ("Base", "res://base.gd", "Base"),
            ("Game", "res://child.gd", ""),
        ] {
            let found = definition(&project, MAIN, source, source.find(word).unwrap())
                .unwrap_or_else(|| panic!("{word}"));
            assert_eq!(found.path, path, "{word}");
            let target = if path == MAIN {
                source.into()
            } else {
                project.source(path).unwrap()
            };
            assert_eq!(&target[found.range.clone()], declared, "{word}");
            assert_eq!(found.range.start, target.find(declared).unwrap(), "{word}");
        }
        assert!(definition(&project, MAIN, source, source.find("print").unwrap()).is_none());
    }
}
