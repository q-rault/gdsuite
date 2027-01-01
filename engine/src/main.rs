mod canvas;
mod desktop;
mod extension;
mod gdscript;
mod navigation;
mod pack;
mod project;
mod script;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod sdl;
mod tree;
mod udp;
mod value;
mod wav;

use anyhow::{Result, bail, ensure};
use script::{Field, Instruction, Script};
use std::{env, io, path::Path, rc::Rc};

#[derive(Clone, Copy, Default)]
struct Position(i32, i32);

impl Position {
    fn new(x: i32, y: i32) -> Result<Self> {
        ensure!(
            x.unsigned_abs() <= 99999 && y.unsigned_abs() <= 99999,
            "coordinate outside supported range"
        );
        Ok(Self(x, y))
    }

    fn translated(self, offset: Self) -> Result<Self> {
        Self::new(self.0 + offset.0, self.1 + offset.1)
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "({}.0, {}.0)", self.0, self.1)
    }
}

#[derive(Default)]
struct Node {
    spatial: Option<[i32; 3]>,
    name: String,
    children: Vec<usize>,
    parent: Option<usize>,
    order: Vec<usize>,
    connections: std::collections::HashMap<String, Vec<String>>,
    queued: bool,
    position: Position,
    script: Rc<Script>,
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [mode, descriptor] = args.as_slice()
        && mode == "--extension-trial"
    {
        return project::extension(Path::new(descriptor));
    }
    if let [mode, root, script] = args.as_slice()
        && mode == "--gdscript-test"
    {
        return gdscript::test(Path::new(root), &script.to_string_lossy());
    }
    if let [mode, root, destination] = args.as_slice()
        && mode == "--export-pack"
    {
        ensure!(
            !Path::new(destination).exists(),
            "choose a new archive path"
        );
        return pack::export(Path::new(root), Path::new(destination));
    }
    if let [mode, path, save, actions @ ..] = args.as_slice()
        && (mode == "--play" || mode == "--replay")
    {
        return canvas::run(
            Path::new(path),
            Path::new(save),
            mode == "--play",
            actions
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect(),
        );
    }
    let [flag, path, separator, input] = args.as_slice() else {
        bail!("usage: gdsuite-engine --path PROJECT -- INTEGER");
    };
    ensure!(
        flag == "--path" && separator == "--",
        "expected --path PROJECT -- INTEGER"
    );
    let mut nodes = project::load(Path::new(path), input.to_string_lossy().parse()?)?;
    tree::run(&mut nodes, &mut io::stdout().lock())
}
