//! Where a project's files are, and its settings.
use std::{collections::HashMap, fs, path::Path};

use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{engine::GodotVersion, project::Project};
use gdsyntax::resource;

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

fn read(root: &Source, uri: &str) -> Result<String> {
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

/// What the engine uses of project.godot. A setting it would ignore is an
/// error, unless it changes nothing when a project runs without a display.
pub struct Settings {
    pub main_scene: String,
    /// Name, path, and whether scripts can use the name.
    pub autoloads: Vec<(String, String, bool)>,
    pub viewport: Option<(i64, i64)>,
    text: String,
}

impl Settings {
    pub fn read(source: &Source) -> Result<Self> {
        let text = read(source, "res://project.godot")?;
        let config = resource::parse_config(text.as_str());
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
        let mut main_scene = None;
        let mut autoloads = vec![];
        let (mut width, mut height) = (None, None);
        for section in config.file().sections() {
            let name = section.name().context("missing section name")?;
            for property in section.properties() {
                let key = format!("{name}/{}", property.key());
                let value = property.value().context("missing setting value")?;
                match key.as_str() {
                    "application/run/main_scene" => main_scene = value.as_str(),
                    // The window has a fixed size, and shows the viewport.
                    "display/window/size/window_width_override"
                    | "display/window/size/window_height_override" => {}
                    "display/window/stretch/mode" => ensure!(
                        value.as_str().as_deref() == Some("viewport"),
                        "unsupported value of {key}"
                    ),
                    "display/window/size/viewport_width" => width = value.as_int(),
                    "display/window/size/viewport_height" => height = value.as_int(),
                    _ if name == "autoload" => {
                        let path = value.as_str().context("expected a path")?;
                        let global = path.starts_with('*');
                        let path = path.trim_start_matches('*').to_owned();
                        autoloads.push((property.key(), path, global));
                    }
                    // Only the editor and the analyzer read these.
                    "application/config/name"
                    | "application/config/description"
                    | "application/config/version"
                    | "application/config/features"
                    | "application/config/icon"
                    | "application/config/tags" => {}
                    _ if name == "editor_plugins"
                        || name == "editor"
                        || key.starts_with("debug/gdscript/warnings/") => {}
                    _ => bail!("unsupported project setting {key}"),
                }
            }
        }
        let main_scene = main_scene.context("missing application/run/main_scene")?;
        ensure!(
            main_scene.starts_with("res://"),
            "the main scene {main_scene} needs a res:// path"
        );
        Ok(Self {
            main_scene,
            autoloads,
            viewport: width.zip(height),
            text,
        })
    }

    /// The scripts, for the analyzer.
    pub fn project(&self, source: &Source) -> Result<Project> {
        let files = match source {
            Source::Directory(root) => return Ok(Project::open(root)),
            Source::Pack(files) => files,
        };
        let mut project = Project::new();
        project.set_godot_version(GodotVersion::of_project_godot(&self.text));
        // Of two scripts declaring one class name, the first path wins.
        let mut paths: Vec<_> = files.keys().collect();
        paths.sort();
        for path in paths {
            let Ok(text) = std::str::from_utf8(&files[path]) else {
                continue;
            };
            if path.ends_with(".gd") {
                project.add_script(path, text);
            } else {
                project.add_text(path, text);
            }
        }
        for (name, path, global) in &self.autoloads {
            if *global {
                project.add_autoload(name, path);
            }
        }
        Ok(project)
    }
}
