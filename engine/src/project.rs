//! Where a project's files are, and its settings.
use std::{collections::HashMap, fs, path::Path};

use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{engine::GodotVersion, project::Project};
use gdsyntax::resource;

pub(crate) enum Source {
    Directory(std::path::PathBuf),
    /// The files of a pack, and the folder it is in.
    Pack(HashMap<String, Vec<u8>>, std::path::PathBuf),
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_file() {
            let folder = path.canonicalize()?;
            let folder = folder.parent().map(Into::into).unwrap_or_default();
            Ok(Self::Pack(crate::pack::read(path)?, folder))
        } else {
            Ok(Self::Directory(path.canonicalize()?))
        }
    }

    /// Whether there is a file at this `res://` path.
    pub fn has(&self, uri: &str) -> bool {
        match self {
            Self::Directory(root) => uri
                .strip_prefix("res://")
                .is_some_and(|relative| root.join(relative).is_file()),
            Self::Pack(files, _) => files.contains_key(uri),
        }
    }

    /// The files whose name ends so, in the order the editor finds them. As for it, a folder
    /// whose name starts with a dot, or with a `.gdignore`, is not of the project.
    pub fn find(&self, end: &str) -> Result<Vec<String>> {
        let mut found = vec![];
        match self {
            Self::Directory(root) => search(root, "res://", end, &mut found)?,
            Self::Pack(files, _) => {
                found.extend(files.keys().filter(|f| f.ends_with(end)).cloned());
                found.sort();
            }
        }
        Ok(found)
    }
}

fn search(folder: &Path, uri: &str, end: &str, found: &mut Vec<String>) -> Result<()> {
    let mut folders = vec![];
    let mut files = vec![];
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        if kind.is_dir() && !name.starts_with('.') {
            folders.push(name);
        } else if kind.is_file() && name.ends_with(end) {
            files.push(format!("{uri}{name}"));
        }
    }
    folders.sort();
    files.sort();
    found.append(&mut files);
    for name in folders {
        let inner = folder.join(&name);
        let is_apart = [".gdignore", "project.godot"]
            .iter()
            .any(|f| inner.join(f).exists());
        if !is_apart {
            search(&inner, &format!("{uri}{name}/"), end, found)?;
        }
    }
    Ok(())
}

/// Where the files with a UID are, as the editor noted it. Godot knows no
/// other UID when it runs a project.
#[derive(Default)]
pub(crate) struct Uids(Option<HashMap<u64, String>>);

impl Uids {
    pub fn read(source: &Source) -> Result<Self> {
        const CACHE: &str = "res://.godot/uid_cache.bin";
        if !source.has(CACHE) {
            return Ok(Self::default());
        }
        Self::parse(&read_bytes(source, CACHE)?).with_context(|| format!("invalid {CACHE}"))
    }

    fn parse(mut bytes: &[u8]) -> Result<Self> {
        let mut take = |len: usize| bytes.split_off(..len).context("the file is truncated");
        let mut found = HashMap::new();
        for _ in 0..u32::from_le_bytes(take(4)?.try_into()?) {
            let id = u64::from_le_bytes(take(8)?.try_into()?);
            let len = u32::from_le_bytes(take(4)?.try_into()?);
            let path = std::str::from_utf8(take(len as usize)?)?;
            found.insert(id, path.to_owned());
        }
        Ok(Self(Some(found)))
    }

    pub fn path(&self, id: u64) -> Option<&str> {
        self.0.as_ref()?.get(&id).map(String::as_str)
    }

    /// Whether the project has that note.
    pub fn are_known(&self) -> bool {
        self.0.is_some()
    }

    /// The path a `uid://` stands for, or the path itself.
    pub fn locate(&self, path: &str) -> Result<Option<String>> {
        let Some(id) = path.strip_prefix("uid://") else {
            return Ok(Some(path.to_owned()));
        };
        let id = uid(id).with_context(|| format!("invalid UID {path}"))?;
        Ok(self.path(id).map(str::to_owned))
    }
}

/// The number that the text after `uid://` writes.
pub(crate) fn uid(text: &str) -> Option<u64> {
    let id = text.bytes().try_fold(0u64, |id, c| {
        let digit = match c {
            b'a'..=b'z' => c - b'a',
            b'0'..=b'9' => c - b'0' + 25,
            _ => return None,
        };
        Some(id.wrapping_mul(34).wrapping_add(digit.into()))
    })?;
    Some(id & (u64::MAX >> 1))
}

fn read(root: &Source, uri: &str) -> Result<String> {
    Ok(String::from_utf8(read_bytes(root, uri)?)?)
}

pub(crate) fn read_bytes(root: &Source, uri: &str) -> Result<Vec<u8>> {
    let root = match root {
        Source::Directory(root) => root,
        Source::Pack(files, _) => {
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
    pub name: String,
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
        let uids = Uids::read(source)?;
        let locate = |path: &str| {
            let found = uids.locate(path)?;
            found.with_context(|| format!("no file has the UID {path}"))
        };
        let mut main_scene = None;
        let mut title = None;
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
                        let path = locate(path.trim_start_matches('*'))?;
                        autoloads.push((property.key(), path, global));
                    }
                    // Only the editor and the analyzer read these.
                    "application/config/name" => title = value.as_str(),
                    "application/config/description"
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
        let main_scene = locate(&main_scene.context("missing application/run/main_scene")?)?;
        ensure!(
            main_scene.starts_with("res://"),
            "the main scene {main_scene} needs a res:// path"
        );
        Ok(Self {
            name: title.unwrap_or_default(),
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
            Source::Pack(files, _) => files,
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
