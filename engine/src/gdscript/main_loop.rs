//! Starts a project and runs its frames, as `main.cpp` does.
use super::{
    canvas,
    extension::{self, Moment},
    input,
    object::{Native, Obj},
    resource, settings,
    singletons::{self, ENGINE},
    system,
    tree::Tree,
    value::Value,
    vm,
    window::{self, Window},
};
use crate::{desktop, project};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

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
    /// How many frames there were in how long, since they were last counted.
    counted: (i64, i64),
    /// When the next frame starts at the earliest.
    next: i64,
    /// How long each one lasts at least, in microseconds.
    pace: i64,
    draws: bool,
}

impl Options {
    fn run(self) -> Result<i32> {
        // Godot's first frame counts the time it took to load.
        let last = system::ticks_usec();
        system::open(&self.project, self.args)?;
        system::with_source(settings::load)?;
        singletons::configure()?;
        input::configure()?;
        extension::start()?;
        let autoloads = autoloads()?;
        let features = settings::get("application/config/features")?.show()?;
        let globals = autoloads.iter().filter(|(.., global)| *global);
        let globals = globals.map(|(name, path, _)| (&**name, &**path));
        let mut project =
            system::with_source(|source| Ok(project::scripts(source, &features, globals)))?;
        project.set_engine(extension::engine());
        vm::set_project(project);
        if !matches!(self.output, Output::Headless) {
            window::show([canvas::WIDTH, canvas::HEIGHT].map(|v| v * canvas::SCALE));
        }
        let accepts = [
            settings::flag("application/config/auto_accept_quit")?,
            settings::flag("application/config/quit_on_go_back")?,
        ];
        let tree = Tree::create(accepts, Window::new()?);
        vm::set_tree(tree.clone());
        if let Output::Play(user) | Output::Replay(user) = &self.output {
            ensure!(
                settings::int("display/window/size/viewport_width")? == canvas::WIDTH
                    && settings::int("display/window/size/viewport_height")? == canvas::HEIGHT
                    && &*settings::string("display/window/stretch/mode")? == "viewport",
                "expected a 320x180 viewport, and the stretch mode viewport"
            );
            for name in [
                "application/config/auto_accept_quit",
                "physics/common/physics_interpolation",
            ] {
                let initial = name.ends_with("quit");
                ensure!(
                    settings::flag(name)? == initial,
                    "unsupported value of the project setting {name} with a window"
                );
            }
            system::attach(user);
        } else {
            system::use_data_folder()?;
        }
        load(&tree, &autoloads)?;
        let mut frames = Frames {
            clock: Clock::new(self.fixed_fps),
            last,
            counted: (0, 0),
            next: 0,
            // Without a window to draw, Godot always spares the processor.
            pace: match self.output {
                Output::Headless => {
                    settings::int("application/run/low_processor_mode_sleep_usec")?.max(0)
                }
                _ => 0,
            },
            draws: !matches!(self.output, Output::Headless),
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
                if let Some(key) = input::arrow(event, true) {
                    input::parse(&key)?;
                }
                let goes_on = frames.step()?;
                if let Some(key) = input::arrow(event, false) {
                    input::parse(&key)?;
                }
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

/// The path of a file the settings name.
fn located(path: &str) -> Result<String> {
    system::locate(path)?.with_context(|| format!("no file has the UID {path}"))
}
/// Name, path, and whether scripts can use the name.
fn autoloads() -> Result<Vec<(Rc<str>, String, bool)>> {
    let autoloads = settings::autoloads().into_iter();
    autoloads
        .map(|(name, path, global)| Ok((name, located(&path)?, global)))
        .collect()
}

/// Adds the autoloads, then the main scene, to a tree that hasn't started.
fn load(tree: &Obj, settings: &[(Rc<str>, String, bool)]) -> Result<()> {
    let tree = tree.scene_tree();
    let mut autoloads = vec![];
    for (name, path, global) in settings {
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
    let main_scene = settings::string("application/run/main_scene")?;
    ensure!(!main_scene.is_empty(), "missing application/run/main_scene");
    let main_scene = located(&main_scene)?;
    ensure!(
        main_scene.starts_with("res://"),
        "the main scene {main_scene} needs a res:// path"
    );
    let scene = match vm::load(&main_scene)? {
        Value::Object(o) if matches!(o.native_data, Native::Scene(_)) => {
            resource::instantiate(&o)?.with_context(|| format!("{main_scene} is an empty scene"))?
        }
        _ => bail!("{main_scene} is not a scene"),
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
        input::flush()?;
        let now = system::ticks_usec();
        let elapsed = (now - self.last) as f64 / 1_000_000.;
        self.last = now;
        let (ticks, most, scale) =
            ENGINE.with(|e| (e.ticks.get(), e.max_steps.get(), e.time_scale.get()));
        let physics_delta = 1. / ticks as f64;
        let (mut steps, mut delta) = self.clock.advance(elapsed, ticks as f64);
        ENGINE.with(|e| {
            e.step.set(delta);
            e.fraction.set(self.clock.time / physics_delta);
        });
        // The tree keeps the length the frame had before its steps were limited.
        if self.clock.fixed_fps.is_none() && steps > most {
            delta -= (steps - most) as f64 * physics_delta;
            steps = most;
        }
        let tree = self.tree.scene_tree();
        for _ in 0..steps {
            input::flush_within_frame()?;
            if tree.physics_step(&self.tree, physics_delta * scale)? {
                break;
            }
        }
        input::flush_within_frame()?;
        let quit = tree.process_step(&self.tree, delta * scale)?;
        extension::main_loop(&Moment::Frame)?;
        tree.process_frames.set(tree.process_frames.get() + 1);
        if self.draws {
            ENGINE.with(|e| e.drawn.set(e.drawn.get() + 1));
        }
        self.count((elapsed * 1_000_000.) as i64);
        if !quit {
            self.wait()?;
        }
        Ok(!quit)
    }

    /// Counts the frames of each second.
    fn count(&mut self, elapsed: i64) {
        let (frames, time) = &mut self.counted;
        *frames += 1;
        *time += elapsed;
        if *time > 1_000_000 {
            ENGINE.with(|e| e.fps.set(*frames as f64));
            *time %= 1_000_000;
            *frames = 0;
        }
    }

    /// `OS::add_frame_delay`.
    fn wait(&mut self) -> Result<()> {
        if self.clock.fixed_fps.is_some() {
            return Ok(());
        }
        let sleep = |time: i64| std::thread::sleep(Duration::from_micros(time.max(0) as u64));
        sleep(settings::int("application/run/frame_delay_msec")? * 1000);
        let pace = match ENGINE.with(|e| e.max_fps.get()) {
            0 => self.pace,
            most => self.pace.max(1_000_000 / most),
        };
        if pace > 0 {
            self.next += pace;
            sleep(self.next - system::ticks_usec());
            let now = system::ticks_usec();
            self.next = self.next.max(now - pace).min(now + pace);
        }
        Ok(())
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

    fn steps(&mut self, delta: f64, ticks: f64) -> i64 {
        let fix = ENGINE.with(|e| e.jitter_fix.get());
        self.time += delta;
        let mut steps = (self.time * ticks).floor() as i64;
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
            let possible = (self.time * ticks + fix).floor() as i64;
            update |= possible < least;
            steps = possible.min(least);
        } else if steps > most {
            let possible = (self.time * ticks - fix).floor() as i64;
            update |= possible > most;
            steps = possible.max(most);
        }
        let steps = steps.max(0);
        self.time -= steps as f64 / ticks;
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

    fn advance(&mut self, elapsed: f64, ticks: f64) -> (i64, f64) {
        let fix = ENGINE.with(|e| e.jitter_fix.get());
        let physics = 1. / ticks;
        let mut wanted = match self.fixed_fps {
            Some(fps) => 1. / f64::from(fps),
            None => elapsed,
        };
        let least = f64::from(((wanted / 8.) as f32).max(1e-6));
        wanted += self.deficit;
        let mut steps = self.steps(wanted, ticks);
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
        let deviation = fix * physics;
        delta = clamp(delta, wanted - deviation, wanted + deviation);
        delta = clamp(delta, ahead, ahead + physics);
        delta = delta.max(least);
        self.time = delta - ahead;
        if self.time > physics {
            let extra = (self.time * ticks).floor();
            self.time -= extra * physics;
            steps += extra as i64;
        }
        self.deficit = wanted - delta;
        (steps, delta)
    }
}
