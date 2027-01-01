//! An editor that stays open without a window, and does what
//! `gdsuite-workbench --do SOCKET …` asks: see `check.sh session`.
//! The commands, the clicks and the keys go through the interface itself.

use crate::actions::{self, Focus};
use crate::commands::{Command, RunCommand};
use crate::headless::Host;
use crate::layout::Panel;
use crate::verify::Round;
use crate::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use shared::net::{UnixListener, UnixStream};
use crate::system::parent_id;
use std::rc::Rc;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc as channel;
use std::time::{Duration, Instant};

pub(crate) const SCALE: f32 = 2.;
/// How long Godot can take to answer one command.
const ANSWER: u64 = 20;
/// A session that nobody asks anything ends after this long, or after
/// WORKBENCH_SESSION_IDLE seconds.
const IDLE: Duration = Duration::from_secs(15 * 60);

/// Between two commands, how often the editor looks at what Godot and its timers bring.
const REST: Duration = Duration::from_millis(100);

type Request = (UnixStream, Vec<String>);

/// Nothing in the window took the last command: a dialog or a field was open.
static ABSORBED: AtomicBool = AtomicBool::new(false);

/// Why the editor stopped: the last panic, for the answer to the command that caused it.
static PANIC: Mutex<String> = Mutex::new(String::new());

pub(crate) fn run(mut host: Host<Workbench>, path: &str) -> ! {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        *PANIC.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = info.to_string();
        hook(info);
    }));
    host.cx.update(|cx| cx.set_prompt_builder(gpui::fallback_prompt_renderer));
    // Only what the window lets through comes here.
    host.cx.update(|cx| _ = cx.on_action(|_: &RunCommand, _| ABSORBED.store(true, Ordering::Relaxed)));
    let requests = listen(path);
    // The first start of Godot compiles its shaders.
    let started = Instant::now();
    while !(host.settle() && host.with(|this, _, _| this.loaded())) {
        if !host.open() || started.elapsed() > crate::verify::patience(90) {
            println!("The scene did not show.");
            host.stop(1);
        }
    }
    println!("SESSION READY {path}");
    let idle = std::env::var("WORKBENCH_SESSION_IDLE").ok().and_then(|seconds| seconds.parse().ok()).map_or(IDLE, Duration::from_secs);
    let mut asked = Instant::now();
    let parent = parent_id();
    while host.open() && parent_id() == parent {
        host.catch_up();
        match requests.recv_timeout(REST) {
            Ok((stream, arguments)) => {
                host.reply(stream, &arguments);
                asked = Instant::now();
            }
            Err(_) if asked.elapsed() > idle => {
                println!("SESSION IDLE for {} s", idle.as_secs());
                break;
            }
            Err(_) => {}
        }
    }
    host.stop(0);
}

/// Reads each request on a thread of its own: a client that says nothing holds nobody.
fn listen(path: &str) -> channel::Receiver<Request> {
    let listener = UnixListener::bind(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let (sender, requests) = channel::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let sender = sender.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_ok()
                    && let Ok(arguments) = serde_json::from_str(&line)
                {
                    let _ = sender.send((stream, arguments));
                }
            });
        }
    });
    requests
}

/// `gdsuite-workbench --do SOCKET command arguments…`: prints the answer, and
/// fails when the session refused, or when Godot did.
pub(crate) fn ask(mut arguments: impl Iterator<Item = String>) {
    let socket = arguments.next().unwrap_or_default();
    let mut words: Vec<String> = arguments.collect();
    // The session has a working directory of its own.
    if let [name, file] = words.as_mut_slice()
        && name == "shot"
        && let Ok(whole) = std::path::absolute(&file)
    {
        *file = whole.to_string_lossy().into_owned();
    }
    let answer = exchange(&socket, &words).unwrap_or_else(|error| json!({ "error": format!("the session does not answer: {error}"), "ended": true }));
    if let Some(report) = answer["report"].as_str() {
        print!("{report}");
        std::process::exit(i32::from(answer["passes"] != true));
    }
    println!("{}", serde_json::to_string_pretty(&answer).expect("JSON"));
    if !answer["error"].is_null() || !answer["errors"].is_null() {
        std::process::exit(1);
    }
}

fn exchange(socket: &str, words: &[String]) -> std::io::Result<Value> {
    let mut stream = UnixStream::connect(socket)?;
    // More than one command can wait for its turn, and `layout` is many of them.
    stream.set_read_timeout(Some(crate::verify::patience(ANSWER) * if words.first().is_some_and(|name| name == "layout") { 15 } else { 4 }))?;
    writeln!(stream, "{}", json!(words))?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

impl Host<Workbench> {
    fn reply(&mut self, mut stream: UnixStream, arguments: &[String]) {
        let began = Instant::now();
        let answer = catch_unwind(AssertUnwindSafe(|| self.answer(arguments)));
        let panicked = answer.is_err();
        let mut answer = match answer {
            Ok(Ok(answer)) => answer,
            Ok(Err(error)) => json!({ "error": error }),
            Err(_) => json!({ "error": format!("Workbench stopped: {}", PANIC.lock().unwrap_or_else(|poisoned| poisoned.into_inner())), "ended": true }),
        };
        answer["ms"] = json!(began.elapsed().as_millis() as u64);
        let _ = writeln!(stream, "{answer}");
        if panicked || arguments.first().is_some_and(|name| name == "quit") {
            self.stop(i32::from(panicked));
        }
    }

    /// Godot must not outlive the session, nor a panic keep it from stopping.
    fn stop(&mut self, status: i32) -> ! {
        let _ = catch_unwind(AssertUnwindSafe(|| self.root.update(&mut self.cx, |this, _| {
            this.end_launch();
            this.end_export();
            this.engine.kill();
        })));
        std::process::exit(status);
    }

    pub(crate) fn with<R>(&mut self, read: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) -> R) -> R {
        let root = self.root.clone();
        self.act(|window, cx| root.update(cx, |this, cx| read(this, window, cx)))
    }

    /// Once Godot answers a `turn`, it is done with all that came before. Again,
    /// until an answer asks nothing more. Whether that happened in time, with the
    /// window still open.
    pub(crate) fn settle(&mut self) -> bool {
        let deadline = Instant::now() + crate::verify::patience(ANSWER);
        loop {
            if !self.open() {
                return false;
            }
            let messages = self.with(|this, _, _| this.test.messages);
            let mut round = Round::default();
            loop {
                if round.asks(Instant::now()) {
                    let turn = self.with(|this, _, _| this.ask_turn());
                    round.turn = round.turn.or(turn);
                }
                self.pump();
                if !self.open() || Instant::now() > deadline {
                    return false;
                }
                if self.with(|this, _, _| round.ends(this.test.turned) && this.settled()) {
                    break;
                }
            }
            self.draw();
            if self.with(|this, _, _| this.test.messages) == messages {
                return true;
            }
        }
    }

    fn answer(&mut self, arguments: &[String]) -> Result<Value, String> {
        let word = |index: usize| arguments.get(index).map(String::as_str).ok_or("an argument is missing".to_owned());
        match word(0)? {
            "commands" => {
                let part = arguments.get(1).map(|part| part.to_lowercase()).unwrap_or_default();
                let named = Command::all().map(|command| format!("{command:?} — {}", command.label()));
                return Ok(json!({ "commands": named.filter(|name| name.to_lowercase().contains(&part)).collect::<Vec<_>>() }));
            }
            "run" => {
                let name = word(1)?;
                let command = Command::all().find(|command| format!("{command:?}") == name || command.label() == name).ok_or(format!("no command {name}"))?;
                if !self.with(|this, _, _| this.can_run(command)) {
                    return Err(format!("{name} is not available now"));
                }
                return self.run_command(name, command);
            }
            "select" => {
                word(1)?;
                for (index, path) in arguments[1..].iter().enumerate() {
                    if !self.with(|this, _, _| this.nodes.iter().any(|row| row.path == *path)) {
                        return Err(format!("no node {path}"));
                    }
                    self.with(|this, _, _| this.select(path, index > 0));
                    self.settle();
                }
            }
            "press" => self.click(word(1)?, MouseButton::Left)?,
            "menu" => self.click(word(1)?, MouseButton::Right)?,
            "drag" => self.drag(word(1)?, word(2)?)?,
            // A drag in two words: what comes in the middle of it.
            "hold" => {
                let at = self.hold(word(1)?, word(2)?)?;
                return Ok(json!({ "at": [f32::from(at.x), f32::from(at.y)] }));
            }
            "drop" => {
                let side = |index| word(index).and_then(|side| side.parse::<f32>().map(px).map_err(|error| error.to_string()));
                self.drop(gpui::point(side(1)?, side(2)?));
            }
            // A click in the middle of the 2D or 3D view.
            "press_view" => {
                let position = self.with(|this, _, _| this.view.center());
                self.act(|window, cx| {
                    let down = gpui::MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() };
                    window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                });
                self.drop(position);
            }
            // What `ask_branch` does with the answer of the file dialog, which a test cannot open.
            "save_branch" => {
                let file = std::path::PathBuf::from(word(1)?);
                self.with(|this, _, _| this.save_branch(&file))?;
            }
            "key" => {
                let key = word(1)?;
                let os = self.cx.update(|cx| cx.platform_info().os);
                gpui::Keystroke::parse_with_os(key, os).map_err(|error| error.to_string())?;
                self.act(|window, cx| test_key(key, window, cx));
            }
            "type" => {
                let text = word(1)?;
                self.act(|window, cx| test_text(text, window, cx));
            }
            "resize" => {
                let side = |index| match word(index)?.parse::<f32>() {
                    Ok(side) if (100. ..=8000.).contains(&side) => Ok(px(side)),
                    _ => Err("a side of the window goes from 100 to 8000".to_owned()),
                };
                let room = size(side(1)?, side(2)?);
                self.act(|window, _| window.resize(room));
                self.cx.simulate_window_scale_factor_change(self.window.into(), SCALE);
            }
            "elements" => {
                self.draw();
                let part = arguments.get(1).map(String::as_str).unwrap_or_default();
                return Ok(self.with(|this, _, _| {
                    let shown = this.test.probes.iter().filter(|(name, _)| name.contains(part));
                    json!({ "elements": shown.map(|(name, at)| (name.clone(), json!(numbers(at.bounds)))).collect::<serde_json::Map<_, _>>() })
                }));
            }
            "text" => return Ok(self.with(|this, _, _| json!({ "text": this.document.text() }))),
            "shot" => {
                let file = word(1)?;
                self.settle();
                let mut image = self.cx.capture_screenshot(self.window.into()).map_err(|error| error.to_string())?;
                let (view, shown, cover) = self.with(|this, _, _| (this.view, this.panel_shown(Panel::Viewport), this.covered));
                if shown {
                    demo::under(&mut image, view, cover, SCALE);
                }
                image.save(file).map_err(|error| error.to_string())?;
                return Ok(json!({ "shot": file }));
            }
            // What Godot drew, without the window: the same scene seen the same way gives the same file.
            "picture" => {
                self.settle();
                let (view, room) = self.with(|this, window, _| (this.view, window.viewport_size()));
                let side = |side: Pixels| (f32::from(side) * SCALE).round() as u32;
                let mut image = image::RgbaImage::new(side(room.width), side(room.height));
                demo::under(&mut image, view, None, SCALE);
                let seen = image::imageops::crop_imm(&image, side(view.left()), side(view.top()), side(view.size.width), side(view.size.height));
                seen.to_image().save(word(1)?).map_err(|error| error.to_string())?;
                return Ok(json!({}));
            }
            "layout" => {
                let read = |index| word(index).and_then(|file| std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}")));
                let (report, passes, lists) = self.check_layout(&read(1)?, &read(2)?)?;
                for (index, list) in lists.iter().enumerate() {
                    std::fs::write(word(3 + index)?, list).map_err(|error| format!("{}: {error}", arguments[3 + index]))?;
                }
                return Ok(json!({ "report": report, "passes": passes }));
            }
            "return" => self.with(|this, window, cx| this.window_returned(window, cx)),
            "do" => {
                let (actions, plan) = (word(1)?.to_owned(), arguments.get(2).is_some_and(|word| word == "--plan"));
                return self.run_actions(&actions, plan);
            }
            "state" => {}
            "quit" => return Ok(json!({ "ended": true })),
            other => return Err(format!("no {other}")),
        }
        let settled = self.settle();
        if !self.open() {
            return Ok(json!({ "ended": true }));
        }
        Ok(self.state(settled))
    }

    /// Computes a list of actions, then does them unless only the `plan` is asked.
    fn run_actions(&mut self, text: &str, plan: bool) -> Result<Value, String> {
        let asked = actions::read(text)?;
        let computed = Rc::new(RefCell::new(None));
        let told = computed.clone();
        self.with(|this, _, _| {
            this.compute(asked, Focus::Keep, Box::new(move |_, plan| {
                *told.borrow_mut() = Some(plan);
                Ok(())
            }))
        })?;
        self.settle();
        let computed = match computed.take() {
            None => return Err("Godot did not compute the actions".into()),
            Some(Err(refusal)) => return Ok(json!({ "error": refusal.to_string(), "refused": refusal })),
            Some(Ok(computed)) => computed,
        };
        let mut answer = json!({ "changes": computed.changes, "created": computed.created });
        if plan {
            answer["text"] = json!(computed.text());
            return Ok(answer);
        }
        self.with(|this, _, _| this.apply(computed))?;
        let settled = self.settle();
        let Value::Object(state) = self.state(settled) else { unreachable!("an object") };
        answer.as_object_mut().expect("an object").extend(state);
        Ok(answer)
    }

    /// Runs a command, and fails if it did nothing that it should have done.
    fn run_command(&mut self, name: &str, command: Command) -> Result<Value, String> {
        self.settle();
        // What the command says must not be taken for what the last one said.
        self.with(|this, _, _| this.status.clear());
        let before = self.scene_state();
        // These panels have the same commands for what is theirs.
        let elsewhere = self.with(|this, _, _| this.painting() || this.audio_active() || this.sprites.active || this.tile_sets.active);
        ABSORBED.store(false, Ordering::Relaxed);
        let focus = self.with(|this, _, _| this.focus.clone());
        self.act(|window, cx| focus.dispatch_action(&RunCommand(command), window, cx));
        if ABSORBED.load(Ordering::Relaxed) {
            return Err(match self.with(|this, window, _| (this.dialog(window), this.typing())) {
                (Some(dialog), _) => format!("{name} did nothing: the dialog {dialog} is open"),
                (None, true) => format!("{name} did nothing: a field is being edited"),
                (None, false) => format!("{name} did nothing here"),
            });
        }
        let settled = self.settle();
        if !self.open() {
            return Ok(json!({ "ended": true }));
        }
        let mut state = self.state(settled);
        if state["error"].is_null() && state["errors"].is_null() && !elsewhere && must_act(command) && self.scene_state() == before {
            // The other histories, as that of the project settings, only say what they did.
            let status = state["status"].as_str().unwrap_or_default();
            if status.is_empty() || !matches!(command, Command::Undo | Command::Redo) {
                state["error"] = json!(format!("{name} changed nothing. {status}").trim_end());
            }
        }
        Ok(state)
    }

    /// The scene, and what a command can open, without what the editor says of it.
    fn scene_state(&mut self) -> (String, Value) {
        let text = self.with(|this, _, _| this.document.text().to_owned());
        let errors = self.with(|this, _, _| (std::mem::take(&mut this.test.errors), this.test.refused.take()));
        let mut state = self.state(true);
        self.with(|this, _, _| (this.test.errors, this.test.refused) = errors);
        state["status"].take();
        state["palette"] = json!(self.with(|this, _, _| this.add_palette));
        (text, state)
    }

    fn state(&mut self, settled: bool) -> Value {
        self.with(|this, window, _| {
            let (steps, done) = this.document.steps();
            let mut state = json!({
                "status": this.status,
                "scene": this.scene,
                "selection": *this.selected_paths,
                "dirty": this.document.dirty(),
                "undo": steps[..done].to_vec(),
                "nodes": this.nodes.len(),
                "panels": Panel::ALL.into_iter().filter(|panel| this.panel_shown(*panel)).map(|panel| format!("{panel:?}")).collect::<Vec<_>>(),
                "window": numbers(Bounds::new(Default::default(), window.viewport_size())),
                "typing": this.number_input.is_some() || this.rename_input.is_some(),
                "dialog": this.dialog(window),
            });
            let errors = std::mem::take(&mut this.test.errors);
            if !errors.is_empty() {
                state["errors"] = json!(errors);
            }
            if let Some(refused) = this.test.refused.take() {
                state["error"] = json!(refused);
            }
            if !settled {
                state["error"] = json!("Godot did not finish in time");
            }
            state
        })
    }
}

/// Whether actions.toml says that the command changes the scene: all those of the scene
/// tree, but the `quiet` ones. A history has to have something to give back.
fn must_act(command: Command) -> bool {
    let domains: toml::Table = toml::from_str(include_str!("actions.toml")).expect("actions.toml");
    let name = format!("{command:?}");
    let listed = |action: &toml::Value| action.get("command").and_then(toml::Value::as_str) == Some(&name) && action.get("quiet").is_none();
    matches!(command, Command::Undo | Command::Redo) || domains["Scene tree"].as_array().is_some_and(|actions| actions.iter().any(listed))
}

impl Workbench {
    /// The dialog that waits for an answer. Most have this name among the `elements`, after `floating:`.
    fn dialog(&self, window: &Window) -> Option<&'static str> {
        let open = [
            (window.has_active_prompt(), "quit"),
            (self.external.asked.is_some(), "newer-files"),
            (self.node_classes.dialog.is_some(), "create"),
            (self.tree_tools.renaming.is_some(), "rename"),
            (self.sprites.cutter.is_some(), "cutter"),
            (self.command_search.is_some(), "search"),
        ];
        open.into_iter().find_map(|(open, name)| open.then_some(name))
    }

    /// Whether the scene is there, or Godot refused it.
    fn loaded(&self) -> bool {
        !self.nodes.is_empty() || !self.test.errors.is_empty() || self.document.is_empty()
    }

    /// Whether nothing waits for Godot. The editor may wait for the user.
    fn settled(&self) -> bool {
        // G, R and S wait for the pointer, not for Godot.
        let gesture = self.viewport_drag.as_ref().is_some_and(|drag| drag.modal.is_some() && !drag.ending);
        self.frames
            && (!self.busy() || gesture)
            && !self.external.working()
            && !self.selecting.awaiting()
            && self.waiting.is_empty()
            && self.properties.pending.is_none()
            && self.properties.pending_edit.is_none()
            && !self.exports.listing()
    }
}

pub(crate) fn numbers(bounds: Bounds<Pixels>) -> [i32; 4] {
    [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(|value| f32::from(value).round() as i32)
}
