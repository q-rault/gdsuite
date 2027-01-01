//! Event-driven CanvasItem subset. The script owns the game state and rules.
use crate::{
    desktop,
    project::read,
    value::{Expression, Locals, Value},
};
use anyhow::{Context, Result, bail, ensure};
use gdsyntax::{
    ast::{self, Expr, Member, Stmt},
    resource,
};
use std::{collections::HashMap, fs, path::Path};

pub fn wave(source: &str) -> Result<Vec<u8>> {
    let file = resource::parse(source);
    ensure!(
        !file.has_errors()
            && file
                .file()
                .section("gd_resource")
                .and_then(|s| s.field_str("type"))
                .as_deref()
                == Some("AudioStreamWAV"),
        "expected WAV resource"
    );
    let section = file.file().section("resource").context("missing WAV")?;
    ensure!(
        section.property("mix_rate").and_then(|v| v.as_int()) == Some(8000)
            && section
                .properties()
                .all(|p| matches!(p.key().as_str(), "mix_rate" | "data")),
        "expected 8 kHz mono PCM"
    );
    let data = section.property("data").context("missing data")?;
    ensure!(
        data.constructor().as_deref() == Some("PackedByteArray"),
        "expected PCM bytes"
    );
    let samples = data.items();
    ensure!(
        !samples.is_empty() && samples.len() <= 8000,
        "expected up to one second"
    );
    let mut wav=b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\0\0\0\0".to_vec();
    let len = samples.len() as u32;
    wav[4..8].copy_from_slice(&(len + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&len.to_le_bytes());
    for sample in samples {
        wav.push(u8::try_from(sample.as_int().context("expected byte")?)? ^ 128);
    }
    Ok(wav)
}

fn load(root: &Path) -> Result<(String, Vec<u8>)> {
    let root = crate::project::Source::open(root)?;
    let config = resource::parse_config(read(&root, "res://project.godot")?);
    ensure!(!config.has_errors(), "invalid project");
    let main = config
        .file()
        .section("application")
        .and_then(|s| s.property("run/main_scene"))
        .and_then(|v| v.as_str())
        .context("missing main scene")?;
    let display = config
        .file()
        .section("display")
        .context("missing viewport")?;
    for (key, n) in [
        ("window/size/viewport_width", 320),
        ("window/size/viewport_height", 180),
    ] {
        ensure!(
            display.property(key).and_then(|v| v.as_int()) == Some(n),
            "expected 320x180 viewport"
        );
    }
    let scene = resource::parse(read(&root, &main)?);
    let mut resources = HashMap::new();
    let mut nodes = Vec::new();
    ensure!(!scene.has_errors(), "invalid scene");
    for section in scene.file().sections() {
        match section.name().as_deref() {
            Some("ext_resource") => {
                resources.insert(
                    section.field_str("id").context("missing id")?,
                    section.field_str("path").context("missing path")?,
                );
            }
            Some("node") => nodes.push(section),
            Some("gd_scene") => {}
            _ => bail!("unsupported canvas section"),
        }
    }
    let [node] = nodes.as_slice() else {
        bail!("expected one canvas node")
    };
    ensure!(
        node.field_str("type").as_deref() == Some("AudioStreamPlayer2D")
            && node
                .properties()
                .all(|p| matches!(p.key().as_str(), "stream" | "script")),
        "expected AudioStreamPlayer2D"
    );
    let path = |key: &str| -> Result<&String> {
        let id = node
            .property(key)
            .and_then(|v| v.ext_resource_id())
            .context("missing external resource")?;
        resources.get(&id).context("unknown resource")
    };
    let stream = path("stream")?;
    let audio = if stream.ends_with(".wav") {
        crate::wav::import(&crate::project::read_bytes(&root, stream)?)?
    } else {
        wave(&read(&root, stream)?)?
    };
    Ok((read(&root, path("script")?)?, audio))
}

struct Canvas<'a> {
    globals: Locals,
    methods: HashMap<String, (Option<String>, ast::Suite)>,
    args: Vec<String>,
    save: &'a Path,
    pixels: Vec<u32>,
    sound: bool,
    dirty: bool,
    budget: usize,
}

fn eval(expr: Expr, vars: &Locals) -> Result<Value> {
    Expression::compile(expr)?.eval(vars)
}
fn tokens(expr: &Expr) -> String {
    ast::code_tokens(expr.syntax())
        .map(|t| t.text().to_owned())
        .collect()
}

impl<'a> Canvas<'a> {
    fn new(source: &str, save: &'a Path, args: Vec<String>) -> Result<Self> {
        let parsed = gdsyntax::parse(source);
        ensure!(
            parsed.errors().is_empty(),
            "invalid script: {:?}",
            parsed.errors()
        );
        let mut globals = Locals::new();
        let mut methods = HashMap::new();
        for member in parsed.file().members() {
            match member {
                Member::Var(v) => {
                    let value = eval(v.initializer().context("missing initializer")?, &globals)?;
                    globals.insert(v.name().context("missing variable")?.text().into(), value);
                }
                Member::Func(f) => {
                    let params = f
                        .params()
                        .context("missing parameters")?
                        .params()
                        .collect::<Vec<_>>();
                    ensure!(params.len() <= 1, "expected at most one argument");
                    let param = params
                        .first()
                        .and_then(|p| p.name())
                        .map(|n| n.text().to_owned());
                    methods.insert(
                        f.name().context("missing method")?.text().into(),
                        (param, f.body().context("missing body")?),
                    );
                }
                _ => bail!("unsupported canvas member"),
            }
        }
        Ok(Self {
            globals,
            methods,
            args,
            save,
            pixels: vec![0; 320 * 180],
            sound: false,
            dirty: true,
            budget: 100000,
        })
    }

    fn call(&mut self, name: &str, arg: Option<Value>, depth: usize) -> Result<()> {
        ensure!(depth < 24, "canvas recursion limit");
        let (param, body) = self
            .methods
            .get(name)
            .with_context(|| format!("unknown method {name}"))?
            .clone();
        let mut vars = self.globals.clone();
        ensure!(param.is_some() == arg.is_some(), "wrong arity");
        if let Some((param, value)) = param.zip(arg) {
            vars.insert(param, value);
        }
        self.execute(body, &mut vars, depth)
    }

    fn execute(&mut self, body: ast::Suite, vars: &mut Locals, depth: usize) -> Result<()> {
        ensure!(depth < 24, "canvas nesting limit");
        for stmt in body.statements() {
            self.budget = self.budget.checked_sub(1).context("instruction limit")?;
            match stmt {
                Stmt::Var(v) => {
                    let name = v.name().context("missing local")?;
                    let value = eval(v.initializer().context("missing initializer")?, vars)?;
                    ensure!(
                        vars.insert(name.text().into(), value).is_none(),
                        "shadowing unsupported"
                    );
                }
                Stmt::If(i) => {
                    ensure!(
                        i.else_clause().is_none() && i.elif_clauses().next().is_none(),
                        "unsupported else"
                    );
                    let Value::Bool(test) =
                        eval(i.condition().context("missing condition")?, vars)?
                    else {
                        bail!("expected boolean")
                    };
                    if test {
                        self.execute(i.body().context("missing if body")?, vars, depth + 1)?;
                    }
                }
                Stmt::For(f) => {
                    ensure!(
                        tokens(&f.iterable().context("missing iterable")?)
                            == "OS.get_cmdline_user_args()",
                        "expected user arguments"
                    );
                    for arg in self.args.clone() {
                        vars.insert(
                            f.variable().context("missing variable")?.text().into(),
                            Value::Text(arg),
                        );
                        self.execute(f.body().context("missing loop")?, vars, depth + 1)?;
                    }
                }
                Stmt::Expr(s) => match s.expr() {
                    Some(Expr::Assignment(a)) => {
                        let Some(Expr::Name(n)) = a.target() else {
                            bail!("expected variable")
                        };
                        ensure!(
                            a.operator().is_some_and(|op| op.text() == "="),
                            "expected assignment"
                        );
                        let name = n.name().context("missing variable")?;
                        let value = eval(a.value().context("missing value")?, vars)?;
                        *vars.get_mut(name.text()).context("unknown variable")? = value.clone();
                        if let Some(global) = self.globals.get_mut(name.text()) {
                            *global = value;
                        }
                    }
                    Some(Expr::Call(c)) => {
                        let name = tokens(&c.callee().context("missing callee")?);
                        let args = c.arguments().collect::<Vec<_>>();
                        match (name.as_str(), args.as_slice()) {
                            ("queue_redraw", []) => self.dirty = true,
                            ("play", []) => self.sound = true,
                            ("print", args) => {
                                let mut line = String::new();
                                for arg in args {
                                    line.push_str(&eval(arg.clone(), vars)?.display()?);
                                }
                                println!("{line}");
                            }
                            ("draw_rect", [Expr::Call(rect), Expr::Call(color)]) => {
                                ensure!(
                                    tokens(&rect.callee().context("missing rect")?) == "Rect2"
                                        && tokens(&color.callee().context("missing color")?)
                                            == "Color",
                                    "expected Rect2 and Color"
                                );
                                let parts = rect
                                    .arguments()
                                    .map(|e| eval(e, vars))
                                    .collect::<Result<Vec<_>>>()?;
                                let [Value::Int(x), Value::Int(y), Value::Int(w), Value::Int(h)] =
                                    parts.as_slice()
                                else {
                                    bail!("expected integer rectangle")
                                };
                                let colors = color
                                    .arguments()
                                    .map(|e| eval(e, vars))
                                    .collect::<Result<Vec<_>>>()?;
                                let [Value::Text(hex)] = colors.as_slice() else {
                                    bail!("expected RGB")
                                };
                                let rgb = u32::from_str_radix(hex, 16)?;
                                for row in (*y).max(0)..y.saturating_add(*h).min(180) {
                                    for col in (*x).max(0)..x.saturating_add(*w).min(320) {
                                        self.pixels[(row * 320 + col) as usize] = rgb;
                                    }
                                }
                            }
                            (method, [value]) if method.ends_with(".store_string") => {
                                let Some(Expr::Attribute(attr)) = c.callee() else {
                                    bail!("expected file")
                                };
                                let Some(Expr::Call(open)) = attr.base() else {
                                    bail!("expected FileAccess.open")
                                };
                                let args = open.arguments().collect::<Vec<_>>();
                                let [uri, mode] = args.as_slice() else {
                                    bail!("expected path and mode")
                                };
                                ensure!(
                                    tokens(&open.callee().context("missing open")?)
                                        == "FileAccess.open"
                                        && tokens(mode) == "FileAccess.WRITE",
                                    "expected write mode"
                                );
                                let Value::Text(uri) = eval(uri.clone(), vars)? else {
                                    bail!("expected path")
                                };
                                let filename =
                                    uri.strip_prefix("user://").context("expected user path")?;
                                ensure!(
                                    filename.ends_with(".txt")
                                        && filename.chars().all(|c| c.is_ascii_alphanumeric()
                                            || matches!(c, '.' | '-' | '_')),
                                    "expected a text filename"
                                );
                                fs::create_dir_all(self.save)?;
                                let path = self.save.join(filename);
                                ensure!(!path.is_symlink(), "refusing save symlink");
                                fs::write(path, eval(value.clone(), vars)?.display()?)?;
                            }
                            (method, args) if args.len() <= 1 => {
                                self.call(
                                    method,
                                    args.first().map(|e| eval(e.clone(), vars)).transpose()?,
                                    depth + 1,
                                )?;
                                vars.extend(self.globals.clone());
                            }
                            _ => bail!("unsupported call {name}"),
                        }
                    }
                    _ => bail!("unsupported expression"),
                },
                _ => bail!("unsupported canvas statement"),
            }
        }
        Ok(())
    }

    fn frame(&mut self, action: &str) -> Result<(Vec<u32>, bool)> {
        self.budget = 100000;
        self.sound = false;
        if action == "start" {
            self.call("_ready", None, 0)?;
        } else {
            self.call("_input", Some(Value::Text(action.into())), 0)?;
        }
        if self.dirty {
            self.pixels.fill(0);
            self.call("_draw", None, 0)?;
            self.dirty = false;
        }
        Ok((self.pixels.clone(), self.sound))
    }
}

pub fn run(root: &Path, save: &Path, play: bool, args: Vec<String>) -> Result<()> {
    let (source, wav) = load(root)?;
    let mut canvas = Canvas::new(&source, save, args)?;
    if play {
        desktop::play(&wav, |action| canvas.frame(action))
    } else {
        let (pixels, _) = canvas.frame("start")?;
        fs::create_dir_all(save)?;
        let mut image = b"P6\n320 180\n255\n".to_vec();
        for pixel in pixels {
            image.extend(&pixel.to_be_bytes()[1..]);
        }
        let frame = save.join("frame.ppm");
        ensure!(!frame.is_symlink(), "refusing framebuffer symlink");
        fs::write(frame, image)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_events_collide_with_wall_and_trigger_score_and_sound() -> Result<()> {
        let root = Path::new("conformance/relay");
        let destination = std::env::temp_dir().join(format!("relay-{}", std::process::id()));
        fs::create_dir(&destination)?;
        let (source, _) = load(root)?;
        let mut game = Canvas::new(&source, &destination, vec![])?;
        let (frame, sound) = game.frame("start")?;
        assert_eq!(frame[90 * 320 + 40], 0x64ebcb);
        assert!(!sound);
        for key in ["ui_right"; 6] {
            assert!(!game.frame(key)?.1);
        }
        assert_eq!(fs::read(destination.join("relay.txt"))?, b"140,90,0");
        for key in ["ui_up"; 2]
            .into_iter()
            .chain(["ui_right"; 6])
            .chain(["ui_down"])
        {
            assert!(!game.frame(key)?.1);
        }
        let (frame, sound) = game.frame("ui_down")?;
        assert!(sound);
        assert_eq!(frame[90 * 320 + 260], 0x64ebcb);
        assert_eq!(frame[90 * 320 + 60], 0xffdb75);
        assert_eq!(frame[8 * 320 + 11], 0xffdb75);
        assert_eq!(fs::read(destination.join("relay.txt"))?, b"260,90,1");
        fs::remove_file(destination.join("relay.txt"))?;
        fs::remove_dir(destination)?;
        Ok(())
    }
}
