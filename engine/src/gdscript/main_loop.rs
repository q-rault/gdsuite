//! Starts a project and runs its frames, as `main.cpp` does.
use super::{
    canvas,
    extension::{self, Moment},
    object::{Native, Obj},
    resource, system,
    tree::Tree,
    value::Value,
    vm,
};
use crate::{desktop, project::Settings};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const ACTIONS: [&str; 4] = ["ui_left", "ui_right", "ui_up", "ui_down"];
const PHYSICS_TICKS: f64 = 60.;
const MAX_PHYSICS_STEPS: i64 = 8;
const JITTER_FIX: f64 = 0.5;
const CONTROL_STEPS: usize = 12;

pub enum Output {
    /// Only what scripts print.
    Headless,
    /// The first frame, in a folder that is also `user://`.
    Replay(PathBuf),
    Play(PathBuf),
}

pub struct Options {
    pub project: PathBuf,
    pub args: Vec<String>,
    /// Ends after this many frames. Zero waits for `quit()`.
    pub frames: i64,
    /// Every frame lasts 1/n seconds, whatever the clock says.
    pub fixed_fps: Option<u32>,
    pub output: Output,
}

pub fn run(options: Options) -> Result<()> {
    vm::start(move || options.run())
}

struct Frames {
    tree: Obj,
    clock: Clock,
    last: i64,
}

impl Options {
    fn run(self) -> Result<i32> {
        // Godot's first frame counts the time it took to load.
        let last = system::ticks_usec();
        system::open(&self.project, self.args)?;
        let settings = system::with_source(Settings::read)?;
        extension::start()?;
        let mut project = system::with_source(|s| settings.project(s))?;
        project.set_engine(extension::engine());
        vm::set_project(project);
        let tree = Tree::create();
        vm::set_tree(tree.clone());
        if let Output::Play(user) | Output::Replay(user) = &self.output {
            ensure!(
                settings.viewport == Some((canvas::WIDTH, canvas::HEIGHT)),
                "expected a 320x180 viewport"
            );
            system::attach(user);
        } else {
            system::use_data_folder(&settings.name);
        }
        load(&tree, &settings)?;
        let mut frames = Frames {
            clock: Clock::new(self.fixed_fps),
            last,
            tree,
        };
        let tree = frames.tree.clone();
        let tree = tree.scene_tree();
        extension::main_loop(&Moment::Startup)?;
        tree.start()?;
        match &self.output {
            Output::Headless => {
                let mut count = 0;
                while frames.step()? && (self.frames == 0 || count + 1 < self.frames) {
                    count += 1;
                }
            }
            Output::Replay(folder) => {
                frames.step()?;
                save_frame(folder, &canvas::render(&tree.nodes())?)?;
            }
            Output::Play(_) => desktop::play(|event| {
                if ACTIONS.contains(&event) {
                    let key = Obj::with("InputEventKey", None, Native::Key(event.into()));
                    tree.input(&Value::Object(key))?;
                }
                let goes_on = frames.step()?;
                Ok(goes_on.then_some((canvas::render(&tree.nodes())?, system::take_sound())))
            })?,
        }
        tree.finish()?;
        extension::main_loop(&Moment::Shutdown)?;
        let code = tree.quit.get().unwrap_or(0);
        drop(frames);
        extension::finish()?;
        Ok(code)
    }
}

/// Adds the autoloads, then the main scene, to a tree that hasn't started.
fn load(tree: &Obj, settings: &Settings) -> Result<()> {
    let tree = tree.scene_tree();
    let mut autoloads = vec![];
    for (name, path, global) in &settings.autoloads {
        let node = match vm::load(path)? {
            Value::Class(class) => match vm::instantiate(&class, vec![])? {
                Value::Object(o) if o.is_node() => o,
                _ => bail!("the autoload {name} is not a Node"),
            },
            Value::Object(o) if matches!(o.native_data, Native::Scene(_)) => {
                let node = resource::instantiate(&o)?;
                node.with_context(|| format!("the autoload {name} is an empty scene"))?
            }
            Value::Object(_) => bail!("the autoload {name} is not a scene"),
            _ => bail!("can't load {path}"),
        };
        node.name_node(name);
        if *global {
            vm::set_autoload(name, &node);
        }
        autoloads.push(node);
    }
    for node in autoloads {
        tree.root.add_child(&node, false)?;
    }
    let scene = match vm::load(&settings.main_scene)? {
        Value::Object(o) if matches!(o.native_data, Native::Scene(_)) => resource::instantiate(&o)?
            .with_context(|| format!("{} is an empty scene", settings.main_scene))?,
        _ => bail!("{} is not a scene", settings.main_scene),
    };
    *tree.current.borrow_mut() = Some(scene.clone());
    tree.root.add_child(&scene, false)
}

fn save_frame(folder: &Path, pixels: &[u32]) -> Result<()> {
    fs::create_dir_all(folder)?;
    let mut image = format!("P6\n{} {}\n255\n", canvas::WIDTH, canvas::HEIGHT).into_bytes();
    for pixel in pixels {
        image.extend(&pixel.to_be_bytes()[1..]);
    }
    let frame = folder.join("frame.ppm");
    ensure!(!frame.is_symlink(), "refusing framebuffer symlink");
    fs::write(frame, image).context("can't write the frame")
}

impl Frames {
    /// `Main::iteration`. Tells whether the project goes on.
    fn step(&mut self) -> Result<bool> {
        let now = system::ticks_usec();
        let elapsed = (now - self.last) as f64 / 1_000_000.;
        self.last = now;
        let (mut steps, mut delta) = self.clock.advance(elapsed);
        let physics_delta = 1. / PHYSICS_TICKS;
        if self.clock.fixed_fps.is_none() && steps > MAX_PHYSICS_STEPS {
            delta -= (steps - MAX_PHYSICS_STEPS) as f64 * physics_delta;
            steps = MAX_PHYSICS_STEPS;
        }
        let tree = self.tree.scene_tree();
        for _ in 0..steps {
            if tree.physics_step(&self.tree, physics_delta)? {
                break;
            }
        }
        let quit = tree.process_step(&self.tree, delta)?;
        extension::main_loop(&Moment::Frame)?;
        tree.process_frames.set(tree.process_frames.get() + 1);
        Ok(!quit)
    }
}

/// `MainTimerSync`: how many physics steps a frame has, and how long it is.
struct Clock {
    fixed_fps: Option<u32>,
    time: f64,
    deficit: f64,
    accumulated: [i64; CONTROL_STEPS],
    typical: [i64; CONTROL_STEPS],
}

impl Clock {
    fn new(fixed_fps: Option<u32>) -> Self {
        let steps = std::array::from_fn(|i| i as i64);
        Self {
            fixed_fps,
            time: 0.,
            deficit: 0.,
            accumulated: steps,
            typical: steps,
        }
    }

    /// The bounds of the average number of physics steps, and how many
    /// frames agree with them.
    fn average(&self) -> (usize, f64, f64) {
        let mut low = self.typical[0] as f64;
        let mut high = low + 1.;
        for (i, &typical) in self.typical.iter().enumerate().skip(1) {
            let typical = typical as f64;
            let least = typical / (i + 1) as f64;
            if least > high {
                return (i, low, high);
            }
            low = low.max(least);
            let most = (typical + 1.) / (i + 1) as f64;
            if most < low {
                return (i, low, high);
            }
            high = high.min(most);
        }
        (CONTROL_STEPS, low, high)
    }

    fn steps(&mut self, delta: f64) -> i64 {
        self.time += delta;
        let mut steps = (self.time * PHYSICS_TICKS).floor() as i64;
        let (mut least, mut most) = (self.typical[0], self.typical[0] + 1);
        let mut update = false;
        for i in 0..CONTROL_STEPS - 1 {
            let left = self.typical[i + 1] - self.accumulated[i];
            if left > most || left + 1 < least {
                update = true;
                break;
            }
            least = least.max(left);
            most = most.min(left + 1);
        }
        if steps < least {
            let possible = (self.time * PHYSICS_TICKS + JITTER_FIX).floor() as i64;
            update |= possible < least;
            steps = possible.min(least);
        } else if steps > most {
            let possible = (self.time * PHYSICS_TICKS - JITTER_FIX).floor() as i64;
            update |= possible > most;
            steps = possible.max(most);
        }
        let steps = steps.max(0);
        self.time -= steps as f64 / PHYSICS_TICKS;
        for i in (0..CONTROL_STEPS - 1).rev() {
            self.accumulated[i + 1] = self.accumulated[i] + steps;
        }
        self.accumulated[0] = steps;
        if update {
            for (typical, done) in self.typical.iter_mut().zip(self.accumulated) {
                *typical = (*typical).clamp(done - 1, done);
            }
        }
        steps
    }

    fn advance(&mut self, elapsed: f64) -> (i64, f64) {
        let physics = 1. / PHYSICS_TICKS;
        let mut wanted = match self.fixed_fps {
            Some(fps) => 1. / f64::from(fps),
            None => elapsed,
        };
        let least = f64::from(((wanted / 8.) as f32).max(1e-6));
        wanted += self.deficit;
        let mut steps = self.steps(wanted);
        let mut delta = wanted;
        let ahead = delta - self.time;
        let clamp = |v: f64, low: f64, high: f64| {
            if v < low {
                low
            } else if v > high {
                high
            } else {
                v
            }
        };
        let (consistent, low, high) = self.average();
        if consistent > 3 {
            delta = clamp(delta, low * physics, high * physics);
        }
        let deviation = JITTER_FIX * physics;
        delta = clamp(delta, wanted - deviation, wanted + deviation);
        delta = clamp(delta, ahead, ahead + physics);
        delta = delta.max(least);
        self.time = delta - ahead;
        if self.time > physics {
            let extra = (self.time * PHYSICS_TICKS).floor();
            self.time -= extra * physics;
            steps += extra as i64;
        }
        self.deficit = wanted - delta;
        (steps, delta)
    }
}
