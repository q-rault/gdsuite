mod desktop;
mod extension;
mod gdscript;
mod navigation;
mod pack;
mod project;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod sdl;
mod udp;
mod wav;

use anyhow::{Context, Result, bail, ensure};
use gdscript::{Options, Output};
use std::{env, ffi::OsString, path::Path};

const USAGE: &str = "usage: gdsuite-engine --path PROJECT [--quit-after FRAMES] [--fixed-fps FPS] \
                     [-- ARGUMENTS...]";

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect()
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
        return gdscript::run(Options {
            project: path.into(),
            args: strings(actions),
            frames: 1,
            fixed_fps: None,
            output: if mode == "--play" {
                Output::Play(save.into())
            } else {
                Output::Replay(save.into())
            },
        });
    }
    let [flag, path, rest @ ..] = args.as_slice() else {
        bail!(USAGE);
    };
    ensure!(flag == "--path", USAGE);
    let mut options = Options {
        project: path.into(),
        args: vec![],
        frames: 1,
        fixed_fps: None,
        output: Output::Headless,
    };
    let mut rest = rest;
    while let [flag, after @ ..] = rest {
        if flag == "--" {
            options.args = strings(after);
            break;
        }
        let [value, after @ ..] = after else {
            bail!(USAGE);
        };
        let number: u32 = value
            .to_str()
            .and_then(|v| v.parse().ok())
            .with_context(|| format!("expected a number after {}", flag.to_string_lossy()))?;
        match flag.to_str() {
            Some("--quit-after") => options.frames = number.into(),
            Some("--fixed-fps") if number > 0 => options.fixed_fps = Some(number),
            _ => bail!(USAGE),
        }
        rest = after;
    }
    gdscript::run(options)
}
