use std::{collections::HashMap, fs, path::Path, rc::Rc};

use anyhow::{Context, Result, bail, ensure};
use gdsyntax::resource::{self, Section};

use crate::value::{Expression, Value};
use crate::{Node, Position, script};

pub fn extension(descriptor: &Path) -> Result<()> {
    let config = resource::parse_config(fs::read_to_string(descriptor)?);
    ensure!(!config.has_errors(), "invalid extension descriptor");
    let setting = |section: &str, key: &str| {
        config
            .file()
            .section(section)
            .and_then(|s| s.property(key))
            .and_then(|v| v.as_str())
            .with_context(|| format!("missing {section}/{key}"))
    };
    let symbol = setting("configuration", "entry_symbol")?;
    ensure!(
        !symbol.is_empty()
            && symbol
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "invalid entry symbol"
    );
    ensure!(
        setting("configuration", "compatibility_minimum")? == "4.8",
        "expected a 4.8 descriptor"
    );
    let target = format!("{}.{}", std::env::consts::OS, std::env::consts::ARCH);
    let uri = setting("libraries", &target)?;
    let root = descriptor
        .canonicalize()?
        .parent()
        .context("missing project root")?
        .to_owned();
    let library = root
        .join(uri.strip_prefix("res://").context("expected res://")?)
        .canonicalize()?;
    ensure!(library.starts_with(root), "library outside project");
    crate::extension::run(&library, symbol.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))
}

pub(crate) enum Source {
    Directory(std::path::PathBuf),
    Pack(HashMap<String, Vec<u8>>),
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_file() {
            Ok(Self::Pack(crate::pack::read(path)?))
        } else {
            Ok(Self::Directory(path.canonicalize()?))
        }
    }
}

fn resource_name(root: &Source, path: &str) -> Result<String> {
    let parsed = resource::parse(read(root, path)?);
    ensure!(!parsed.has_errors(), "invalid resource");
    let mut sections = parsed.file().sections();
    let header = sections.next().context("missing header")?;
    ensure!(
        header.name().as_deref() == Some("gd_resource")
            && header.field_str("type").as_deref() == Some("Resource")
            && header.field("format").and_then(|v| v.as_int()) == Some(3),
        "expected format 3 Resource"
    );
    let data = sections.next().context("missing resource")?;
    ensure!(
        data.name().as_deref() == Some("resource") && sections.next().is_none(),
        "unsupported resource sections"
    );
    ensure!(
        data.properties().all(|p| p.key() == "resource_name"),
        "unsupported resource property"
    );
    data.property("resource_name")
        .and_then(|v| v.as_str())
        .context("expected resource_name")
}

pub(crate) fn read(root: &Source, uri: &str) -> Result<String> {
    Ok(String::from_utf8(read_bytes(root, uri)?)?)
}

pub(crate) fn read_bytes(root: &Source, uri: &str) -> Result<Vec<u8>> {
    let root = match root {
        Source::Directory(root) => root,
        Source::Pack(files) => {
            return files
                .get(uri)
                .cloned()
                .with_context(|| format!("missing packed resource {uri}"));
        }
    };
    let relative = uri.strip_prefix("res://").context("expected res:// path")?;
    let path = root
        .join(relative)
        .canonicalize()
        .with_context(|| format!("resolve {uri}"))?;
    ensure!(path.starts_with(root), "resource outside project: {uri}");
    fs::read(path).with_context(|| format!("read {uri}"))
}

fn fields(section: &Section, allowed: &[&str]) -> Result<()> {
    for field in section.header().context("missing header")?.fields() {
        let key = field.name().context("missing field name")?;
        ensure!(
            allowed.contains(&key.as_str()),
            "unsupported header field {key}"
        );
    }
    Ok(())
}

pub fn load(path: &Path, input: i32) -> Result<Vec<Node>> {
    let root = Source::open(path)?;
    let config = resource::parse_config(read(&root, "res://project.godot")?);
    ensure!(
        !config.has_errors(),
        "invalid project.godot: {:?}",
        config.errors()
    );
    for property in config.file().properties() {
        ensure!(
            property.key() == "config_version"
                && property.value().and_then(|v| v.as_int()) == Some(5),
            "expected config_version=5, found {}",
            property.key()
        );
    }
    for section in config.file().sections() {
        ensure!(
            section.name().as_deref() == Some("application"),
            "unsupported project section {:?}",
            section.name()
        );
        for p in section.properties() {
            ensure!(
                matches!(p.key().as_str(), "config/name" | "run/main_scene"),
                "unsupported project setting {}",
                p.key()
            );
        }
    }
    let main = config
        .file()
        .section("application")
        .and_then(|s| s.property("run/main_scene"))
        .and_then(|v| v.as_str())
        .context("missing application/run/main_scene")?;
    let scene = resource::parse(read(&root, &main)?);
    ensure!(!scene.has_errors(), "invalid {main}: {:?}", scene.errors());
    let mut sections = scene.file().sections();
    let header = sections.next().context("empty scene")?;
    ensure!(
        header.name().as_deref() == Some("gd_scene")
            && header.field("format").and_then(|v| v.as_int()) == Some(3),
        "expected gd_scene format 3"
    );
    fields(&header, &["format", "load_steps", "uid"])?;
    let mut scripts = HashMap::new();
    let mut resources = HashMap::<String, Value>::new();
    let mut paths = HashMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    for section in sections {
        match section.name().as_deref() {
            Some("ext_resource") => {
                fields(&section, &["type", "path", "id", "uid"])?;
                ensure!(
                    section.field_str("type").as_deref() == Some("Script"),
                    "only Script resources supported"
                );
                let uri = section.field_str("path").context("missing script path")?;
                let id = section.field_str("id").context("missing script id")?;
                let mut script =
                    script::compile(&read(&root, &uri)?, input).with_context(|| uri)?;
                for instruction in script.methods.values().flatten() {
                    if let script::Instruction::Let(_, Expression::Preload(path)) = instruction {
                        if !resources.contains_key(path) {
                            let resource = if path.ends_with(".gdshader") {
                                Value::shader(&read(&root, path)?)?
                            } else {
                                Value::resource(resource_name(&root, path)?)
                            };
                            resources.insert(path.clone(), resource);
                        }
                        script
                            .resources
                            .insert(path.clone(), resources[path].clone());
                    }
                }
                ensure!(
                    scripts.insert(id, Rc::new(script)).is_none(),
                    "duplicate script id"
                );
            }
            Some("node") => {
                fields(&section, &["name", "type", "parent", "unique_id"])?;
                let spatial = match section.field_str("type").as_deref() {
                    Some("Node2D") => None,
                    Some("Node3D") => Some([0; 3]),
                    _ => bail!("expected Node2D or Node3D"),
                };
                ensure!(
                    nodes
                        .first()
                        .is_none_or(|n| n.spatial.is_some() == spatial.is_some()),
                    "mixed dimensions unsupported"
                );
                let name = section.field_str("name").context("missing node name")?;
                ensure!(
                    !name.is_empty() && !name.contains(['/', '.', ':', '@', '%', '"']),
                    "invalid node name {name}"
                );
                let mut node = Node {
                    spatial,
                    name,
                    ..Node::default()
                };
                let index = nodes.len();
                let path = if index == 0 {
                    ensure!(
                        section.field("parent").is_none(),
                        "root cannot have a parent"
                    );
                    ".".to_owned()
                } else {
                    let parent = section.field_str("parent").context("missing parent")?;
                    let id: usize = *paths
                        .get(&parent)
                        .with_context(|| format!("unknown parent {parent}"))?;
                    nodes[id].children.push(index);
                    node.parent = Some(id);
                    if parent == "." {
                        node.name.clone()
                    } else {
                        format!("{parent}/{}", node.name)
                    }
                };
                ensure!(paths.insert(path, index).is_none(), "duplicate node path");
                for property in section.properties() {
                    let value = property.value().context("missing property value")?;
                    match property.key().as_str() {
                        "transform" if spatial.is_some() => {
                            let parts = value.items();
                            ensure!(
                                value.constructor().as_deref() == Some("Transform3D")
                                    && parts.len() == 12,
                                "expected Transform3D"
                            );
                            for (part, expected) in parts.iter().zip([1, 0, 0, 0, 1, 0, 0, 0, 1]) {
                                ensure!(part.as_int() == Some(expected), "expected identity basis");
                            }
                            let mut translation = [0; 3];
                            for (component, part) in translation.iter_mut().zip(&parts[9..]) {
                                *component = i32::try_from(
                                    part.as_int().context("integer transform expected")?,
                                )?;
                            }
                            node.spatial = Some(translation);
                        }
                        "position" if spatial.is_none() => {
                            let parts = value.items();
                            ensure!(
                                value.constructor().as_deref() == Some("Vector2")
                                    && parts.len() == 2,
                                "expected Vector2"
                            );
                            let component = |i: usize| -> Result<i32> {
                                Ok(parts[i]
                                    .as_int()
                                    .context("expected integer coordinate")?
                                    .try_into()?)
                            };
                            node.position = Position::new(component(0)?, component(1)?)?;
                        }
                        "script" => {
                            let id = value.ext_resource_id().context("expected ExtResource")?;
                            node.script = scripts.get(&id).context("unknown script id")?.clone();
                        }
                        key => bail!("unsupported node property {key}"),
                    }
                }
                nodes.push(node);
            }
            other => bail!("unsupported scene section {other:?}"),
        }
    }
    ensure!(!nodes.is_empty(), "scene has no root");
    Ok(nodes)
}
