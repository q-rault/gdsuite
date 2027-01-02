mod desktop;
mod gdscript;
mod keymap;
mod navigation;
mod pack;
mod project;
mod regex;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod sdl;
mod udp;
mod wav;

use anyhow::{Context, Result, bail, ensure};
use gdscript::{Options, Output};
use std::{env, ffi::OsString, path::Path};

const USAGE: &str = "usage: gdsuite-engine --path PROJECT [--quit-after FRAMES] [--fixed-fps FPS] \
                     [--no-header] [-- ARGUMENTS...]";

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect()
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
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
    let mut options = Options {
        project: "".into(),
        args: vec![],
        frames: 1,
        fixed_fps: None,
        output: Output::Headless,
    };
    let mut rest = args.as_slice();
    while let [flag, after @ ..] = rest {
        if flag == "--" {
            options.args = strings(after);
            break;
        }
        if flag == "--no-header" {
            // The engine prints none, but extensions look for it.
            rest = after;
            continue;
        }
        let [value, after @ ..] = after else {
            bail!(USAGE);
        };
        let number = || -> Result<u32> {
            let value = value.to_str().and_then(|v| v.parse().ok());
            value.with_context(|| format!("expected a number after {}", flag.to_string_lossy()))
        };
        match flag.to_str() {
            Some("--path") => options.project = value.into(),
            Some("--quit-after") => options.frames = number()?.into(),
            Some("--fixed-fps") => options.fixed_fps = Some(number()?.max(1)),
            _ => bail!(USAGE),
        }
        rest = after;
    }
    ensure!(!options.project.as_os_str().is_empty(), USAGE);
    gdscript::run(options)
}
