//! `InputMap` and `Input`: the actions of the project, and what is pressed, as
//! `input_map.cpp` and `input.cpp` have them. No joypad is ever connected.
use super::{
    event::{EMULATION, INTERNAL, Kind, Status, given, required},
    faults::{failed, refused, report, warn},
    object::Obj,
    settings,
    space::{self, V2},
    system,
    value::{Dict, Value, array, math, packed_ints, text},
    vm, window,
};
use crate::desktop::{CAPTURED, Event, Modifiers, Mouse};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
};

const DEFAULT_DEADZONE: f32 = 0.2;
/// How many events of an action `Input` follows.
const MOST_EVENTS: usize = 32;
const MOUSE_MODES: i64 = 5;
const CURSORS: i64 = 17;
const LEFT: i64 = 1;

const MOUSE_ENTER: i64 = 1002;
const MOUSE_EXIT: i64 = 1003;
const WINDOW_FOCUS_IN: i64 = 1004;
const WINDOW_FOCUS_OUT: i64 = 1005;
const CLOSE_REQUEST: i64 = 1006;
pub const APPLICATION_FOCUS_IN: i64 = 2016;
pub const APPLICATION_FOCUS_OUT: i64 = 2017;

// ---- InputMap ----

struct Action {
    deadzone: f32,
    events: Vec<Obj>,
}

thread_local! {
    static ACTIONS: RefCell<IndexMap<Rc<str>, Action>> = RefCell::default();
}
fn action<R>(name: &str, f: impl FnOnce(&mut Action) -> R) -> Option<R> {
    ACTIONS.with(|actions| actions.borrow_mut().get_mut(name).map(f))
}
fn has_action(name: &str) -> bool {
    action(name, |_| ()).is_some()
}

/// The events of an action, or none if there is no such action.
pub fn events_of(name: &str) -> Vec<Obj> {
    action(name, |action| action.events.clone()).unwrap_or_default()
}

/// `String::similarity`: how many pairs of characters both have.
pub fn similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.;
    }
    let pairs =
        |s: &str| -> Vec<[char; 2]> { s.chars().zip(s.chars().skip(1)).map(Into::into).collect() };
    let (a, b) = (pairs(a), pairs(b));
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    let common = a.iter().filter(|pair| b.contains(pair)).count();
    (2. * common as f32) / (a.len() + b.len()) as f32
}

/// Reports an action that doesn't exist.
fn unknown<V>(value: V, returning: &str, name: &str) -> Result<V> {
    let mut closest = (0., Rc::from(""));
    ACTIONS.with(|actions| {
        for other in actions.borrow().keys() {
            let similarity = similarity(other, name);
            if similarity > closest.0 {
                closest = (similarity, other.clone());
            }
        }
    });
    let mut why = format!("The InputMap action \"{name}\" doesn't exist.");
    if closest.0 >= 0.4 {
        why += &format!(" Did you mean \"{}\"?", closest.1);
    }
    let code = format!("Condition \"!input_map.has(p_action)\" is true.{returning}");
    refused(value, &code, &why)
}

/// `_find_event`: which event of an action this one is.
fn find(name: &str, event: &Obj, exact: bool) -> Result<Option<(usize, Status)>> {
    let Some((deadzone, events)) = action(name, |a| (a.deadzone, a.events.clone())) else {
        return Ok(None);
    };
    let device = event.event_int("device")?;
    for (i, own) in events.iter().enumerate() {
        let accepted = own.event_int("device")?;
        if (accepted == -1 || accepted == device)
            && let Some(status) = own.event_match(event, exact, deadzone)?
        {
            return Ok(Some((i, status)));
        }
    }
    Ok(None)
}
/// `event_get_action_status`. Reports an action that doesn't exist.
fn find_status(event: &Obj, name: &str, exact: bool) -> Result<Option<(usize, Status)>> {
    if !has_action(name) {
        return unknown(None, " Returning: false", name);
    }
    if event.event_kind() != Some(Kind::Action) {
        return find(name, event, exact);
    }
    if &*event.action()? != name {
        return Ok(None);
    }
    let pressed = event.is_event_pressed()?;
    let strength = match pressed {
        true => event.event_float("strength")?,
        false => 0.,
    };
    let index = match usize::try_from(event.event_int("event_index")?) {
        Ok(index) => index,
        Err(_) => events_of(name).len(),
    };
    let status = Status {
        pressed,
        strength,
        raw: strength,
    };
    Ok(Some((index, status)))
}
/// What an event does to an action, or nothing when it isn't one of its events.
pub fn status(event: &Obj, name: &str, exact: bool) -> Result<Option<Status>> {
    Ok(find_status(event, name, exact)?.map(|(_, status)| status))
}

fn add_action(name: &Rc<str>, deadzone: f32) -> Result<()> {
    if has_action(name) {
        let why = format!("InputMap already has action \"{name}\".");
        return failed("input_map.has(p_action)", &why);
    }
    let events = vec![];
    ACTIONS.with(|actions| {
        actions
            .borrow_mut()
            .insert(name.clone(), Action { deadzone, events })
    });
    Ok(())
}
fn add_event(name: &str, event: &Obj) -> Result<()> {
    if !has_action(name) {
        return unknown((), "", name);
    }
    if find(name, event, true)?.is_none() {
        event.use_known_device()?;
        action(name, |action| action.events.push(event.clone()));
    }
    Ok(())
}

fn load_actions() -> Result<()> {
    drop(ACTIONS.with(RefCell::take));
    for property in settings::listed() {
        let Some(name) = property.name.strip_prefix("input/") else {
            continue;
        };
        let Value::Dict(written) = settings::get(&property.name)? else {
            continue;
        };
        let Some(events) = written.get(&text("events")) else {
            continue;
        };
        let deadzone = match written.get(&text("deadzone")) {
            Some(deadzone) => deadzone.to_float()? as f32,
            None => DEFAULT_DEADZONE,
        };
        add_action(&name.into(), deadzone)?;
        for event in events.items().unwrap_or_default() {
            if let Some(event) = given(&event).filter(|o| o.event_kind().is_some()) {
                add_event(name, event)?;
            }
        }
    }
    vm::singleton("InputMap").emit("project_settings_loaded", vec![])
}

pub fn call_map(method: &str, args: &[Value]) -> Result<Option<Value>> {
    const INVALID: &str = "It's not a reference to a valid InputEvent object.";
    let Some(first) = args.first() else {
        return Ok(Some(match method {
            "get_actions" => {
                let names = ACTIONS.with(|a| a.borrow().keys().cloned().collect::<Vec<_>>());
                array(names.into_iter().map(Value::Name).collect())
            }
            "load_from_project_settings" => {
                load_actions()?;
                Value::Nil
            }
            _ => return Ok(None),
        }));
    };
    if method == "event_is_action" {
        let Some(event) = required(first, "p_event", "") else {
            return Ok(Some(Value::Bool(false)));
        };
        let exact = args.get(2).is_some_and(Value::truthy);
        let found = status(event, &args[1].to_text()?, exact)?;
        return Ok(Some(Value::Bool(found.is_some())));
    }
    let name = first.to_text()?;
    match method {
        "has_action" => return Ok(Some(Value::Bool(has_action(&name)))),
        "add_action" => {
            let deadzone = args
                .get(1)
                .map_or(Ok(DEFAULT_DEADZONE.into()), Value::to_float)?;
            return add_action(&name, deadzone as f32).map(|()| Some(Value::Nil));
        }
        "action_get_events" => {
            let events = events_of(&name).into_iter().map(Value::Object);
            return Ok(Some(array(events.collect())));
        }
        _ => {}
    }
    let (failure, returning) = match method {
        "action_has_event" => (Value::Bool(false), " Returning: false"),
        "action_get_deadzone" => (Value::Float(0.), " Returning: 0.0f"),
        "get_action_description" => (text(""), " Returning: String()"),
        _ => (Value::Nil, ""),
    };
    let event = match method {
        "action_has_event" | "action_add_event" | "action_erase_event" => {
            let why = if method == "action_add_event" {
                INVALID
            } else {
                ""
            };
            match required(&args[1], "p_event", why) {
                Some(event) => Some(event),
                None => return Ok(Some(failure)),
            }
        }
        _ => None,
    };
    if !has_action(&name) {
        return unknown(Some(failure), returning, &name);
    }
    match (method, event) {
        ("erase_action", _) => {
            let gone = ACTIONS.with(|actions| actions.borrow_mut().shift_remove(&name));
            drop(gone);
        }
        ("get_action_description", _) => {
            let mut parts = vec![];
            for event in events_of(&name) {
                if event.event_kind() == Some(Kind::Key) {
                    parts.push(event.event_text()?);
                }
            }
            return Ok(Some(text(match parts.is_empty() {
                true => "Action has no bound inputs".into(),
                false => parts.join(" or "),
            })));
        }
        ("action_set_deadzone", _) => {
            let deadzone = args[1].to_float()? as f32;
            action(&name, |action| action.deadzone = deadzone);
        }
        ("action_get_deadzone", _) => {
            let deadzone = action(&name, |action| action.deadzone).unwrap_or_default();
            return Ok(Some(Value::Float(deadzone.into())));
        }
        ("action_add_event", Some(event)) => add_event(&name, event)?,
        ("action_has_event", Some(event)) => {
            return Ok(Some(Value::Bool(find(&name, event, true)?.is_some())));
        }
        ("action_erase_event", Some(event)) => {
            if let Some((i, _)) = find(&name, event, true)? {
                let gone = action(&name, |action| action.events.remove(i));
                drop(gone);
                if INPUT.with(|input| input.cache(&name).pressed) {
                    release(&name);
                }
            }
        }
        ("action_erase_events", _) => {
            if INPUT.with(|input| input.cache(&name).pressed) {
                release(&name);
            }
            let gone = action(&name, |action| std::mem::take(&mut action.events));
            drop(gone);
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Nil))
}

// ---- Input ----

/// When an action changed: the frame of each kind, and the event, or none for
/// a script.
#[derive(Clone, Copy, Default)]
struct Change {
    process: Option<i64>,
    physics: Option<i64>,
    event: i64,
}
impl Change {
    fn now(event: i64) -> Self {
        let [process, physics, _] = frames();
        Self {
            process: Some(process),
            // The earliest step that can see it is the next one.
            physics: Some(physics + 1),
            event,
        }
    }
    fn is_now(&self) -> bool {
        match frames() {
            [process, _, 0] => self.process == Some(process),
            [_, physics, _] => self.physics == Some(physics),
        }
    }
}
/// The process and physics frames so far, and whether this is a physics one.
fn frames() -> [i64; 3] {
    vm::tree().map_or([0; 3], |tree| {
        let tree = tree.scene_tree();
        [
            tree.process_frames.get(),
            tree.physics_frames.get(),
            i64::from(tree.in_physics.get()),
        ]
    })
}

const UP: Status = Status {
    pressed: false,
    strength: 0.,
    raw: 0.,
};

struct State {
    pressed: Change,
    released: Change,
    exact: bool,
    /// What a script presses it with.
    called: Option<f32>,
    /// What each event of each device does, and whether it is of a joypad.
    devices: BTreeMap<(i64, usize), (Status, bool)>,
    cache: Status,
}
impl Default for State {
    fn default() -> Self {
        Self {
            pressed: Change::default(),
            released: Change::default(),
            exact: true,
            called: None,
            devices: BTreeMap::new(),
            cache: UP,
        }
    }
}
impl State {
    /// `_update_action_cache`, with as many events as the action has.
    fn refresh(&mut self, events: usize) {
        let mut cache = UP;
        // One more for the events that are actions.
        let known = self.devices.iter().filter(|((_, i), _)| *i <= events);
        for status in known.map(|(_, (status, _))| status) {
            cache.pressed |= status.pressed;
            cache.strength = cache.strength.max(status.strength);
            cache.raw = cache.raw.max(status.raw);
        }
        if let Some(strength) = self.called {
            cache.pressed = true;
            cache.strength = cache.strength.max(strength);
            cache.raw = cache.raw.max(strength);
        }
        self.cache = cache;
    }
}

/// `VelocityTrack`: how fast something moves, on its surface and the screen.
#[derive(Clone, Copy, Default)]
struct Track {
    last: i64,
    velocity: [V2; 2],
    moved: [V2; 2],
    time: f32,
}
impl Track {
    fn new() -> Self {
        Self {
            last: system::ticks_usec(),
            ..Default::default()
        }
    }
    fn update(&mut self, by: [V2; 2]) {
        const LEAST: f32 = 0.1;
        const MOST: f32 = 3.;
        let now = system::ticks_usec();
        let passed = ((now - self.last) as f64 / 1_000_000.) as f32;
        self.last = now;
        if passed > MOST {
            self.velocity = Default::default();
            self.moved = by;
            self.time = 0.;
            return;
        }
        for (moved, by) in self.moved.iter_mut().zip(by) {
            *moved = [moved[0] + by[0], moved[1] + by[1]];
        }
        self.time += passed;
        if self.time >= LEAST {
            self.velocity = self.moved.map(|moved| moved.map(|v| v / self.time));
            self.moved = Default::default();
            self.time = 0.;
        }
    }
}

#[derive(Default)]
struct Input {
    /// The pressed keys, by code, by place and by label.
    keys: [RefCell<BTreeSet<i64>>; 3],
    buttons: Cell<i64>,
    joy_buttons: RefCell<BTreeSet<(i64, i64)>>,
    joy_axes: RefCell<BTreeMap<(i64, i64), f32>>,
    /// The devices whose name was asked: Godot knows them from then on.
    joypads: RefCell<BTreeSet<i64>>,
    vibrations: RefCell<BTreeMap<i64, [f32; 3]>>,
    sensors: RefCell<BTreeMap<&'static str, Value>>,
    actions: RefCell<IndexMap<Rc<str>, State>>,
    mouse: Cell<V2>,
    mouse_track: Cell<Track>,
    touch_tracks: RefCell<BTreeMap<i64, Track>>,
    /// The finger that moves the emulated mouse.
    finger: Cell<Option<i64>>,
    /// The mode and the shape of the mouse.
    wanted: Cell<Mouse>,
    warp: Cell<Option<V2>>,
    unfocused: Cell<bool>,
    waiting: RefCell<VecDeque<Obj>>,
    /// The events given in one frame.
    parsed: RefCell<Vec<Obj>>,
    parsed_frame: Cell<Option<i64>>,
    warned: Cell<bool>,
    accumulates: Cell<bool>,
    agile: Cell<bool>,
    legacy: Cell<bool>,
    mouse_from_touch: Cell<bool>,
    touch_from_mouse: Cell<bool>,
    ignores_joypads: Cell<bool>,
}

thread_local! {
    static INPUT: Input = Input::default();
}

/// Takes what the project sets.
pub fn configure() -> Result<()> {
    INPUT.with(|input| {
        let set = |cell: &Cell<bool>, name| settings::flag(name).map(|on| cell.set(on));
        input.accumulates.set(true);
        input.mouse_track.set(Track::new());
        set(
            &input.legacy,
            "input_devices/compatibility/legacy_just_pressed_behavior",
        )?;
        set(
            &input.ignores_joypads,
            "input_devices/joypads/ignore_joypad_on_unfocused_application",
        )?;
        set(&input.agile, "input_devices/buffering/agile_event_flushing")?;
        set(
            &input.touch_from_mouse,
            "input_devices/pointing/emulate_touch_from_mouse",
        )?;
        set(
            &input.mouse_from_touch,
            "input_devices/pointing/emulate_mouse_from_touch",
        )
    })?;
    load_actions()
}

/// Lets go of every event.
pub fn forget_objects() {
    drop(ACTIONS.with(RefCell::take));
    INPUT.with(|input| {
        drop(input.waiting.take());
        drop(input.parsed.take());
    });
}

impl Input {
    fn cache(&self, name: &str) -> Status {
        self.actions.borrow().get(name).map_or(UP, |a| a.cache)
    }
    fn change<R>(&self, name: &str, f: impl FnOnce(&mut State) -> R) -> R {
        f(self.actions.borrow_mut().entry(name.into()).or_default())
    }
}

fn press(name: &str, strength: f32) {
    let events = events_of(name).len();
    let now = Change::now(0);
    INPUT.with(|input| {
        input.change(name, |state| {
            if !state.cache.pressed {
                state.pressed = now;
            }
            state.exact = true;
            state.called = Some(strength.clamp(0., 1.));
            state.refresh(events);
        });
    });
}
fn release(name: &str) {
    let now = Change::now(0);
    INPUT.with(|input| {
        input.change(name, |state| {
            *state = State {
                pressed: state.pressed,
                released: now,
                ..Default::default()
            };
        });
    });
}

/// Adds an event to those that wait for the next frame.
pub fn parse(event: &Obj) -> Result<()> {
    let [frame, ..] = frames();
    let again = INPUT.with(|input| {
        let gone =
            (input.parsed_frame.replace(Some(frame)) != Some(frame)).then(|| input.parsed.take());
        drop(gone);
        let again = input.parsed.borrow().iter().any(|other| other.is(event));
        if !again {
            input.parsed.borrow_mut().push(event.clone());
        }
        again && !input.warned.replace(true)
    });
    if again {
        warn(
            "An input event object is being parsed more than once in the same frame, which is \
             unsafe.\nIf you are generating events in a script, you have to instantiate a new \
             event instead of sending the same one more than once, unless the original one was \
             sent on an earlier frame.\nYou can call duplicate() on the event to get a new \
             instance with identical values.",
        );
    }
    let wait = || INPUT.with(|input| input.waiting.borrow_mut().push_back(event.clone()));
    if INPUT.with(|input| input.accumulates.get()) {
        let last = INPUT.with(|input| input.waiting.borrow().back().cloned());
        let merged = last.map_or(Ok(false), |last| last.accumulate(event))?;
        if !merged {
            wait();
        }
        Ok(())
    } else if INPUT.with(|input| input.agile.get()) {
        wait();
        Ok(())
    } else {
        deliver(event, false)
    }
}
/// `flush_buffered_events`.
pub fn flush() -> Result<()> {
    while let Some(event) = INPUT.with(|input| input.waiting.borrow_mut().pop_front()) {
        deliver(&event, false)?;
    }
    Ok(())
}
/// The same in the middle of a frame, if the project asks for it.
pub fn flush_within_frame() -> Result<()> {
    match INPUT.with(|input| input.agile.get()) {
        true => flush(),
        false => Ok(()),
    }
}

/// An event that follows from another one.
fn derived(class: &str, from: &Obj, same: &[(&str, &str)]) -> Result<Obj> {
    let event = Obj::new(class, None);
    event.keep_property("device", Value::Int(EMULATION));
    for (to, from_name) in same.iter().chain(&[("window_id", "window_id")]) {
        if let Some(value) = from.native_property(from_name)? {
            event.keep_property(to, value);
        }
    }
    Ok(event)
}

/// Reports a button that isn't one.
pub fn button_mask(button: i64) -> i64 {
    if button == 0 {
        let code =
            "Condition \"p_button == MouseButton::NONE\" is true. Returning: MouseButtonMask::NONE";
        report(code, "");
    }
    match button {
        1..=32 => 1 << (button - 1),
        _ => 0,
    }
}

/// `_parse_input_event_impl`: updates what is pressed, then gives the event to
/// the window.
fn deliver(event: &Obj, emulated: bool) -> Result<()> {
    let vectors = |names: [&str; 2]| -> Result<[V2; 2]> {
        Ok([event.event_vector(names[0])?, event.event_vector(names[1])?])
    };
    const MOVES: [&str; 2] = ["relative", "screen_relative"];
    const VELOCITIES: [&str; 2] = ["velocity", "screen_velocity"];
    let emulates_touch = !emulated && INPUT.with(|input| input.touch_from_mouse.get());
    let emulates_mouse = INPUT.with(|input| input.mouse_from_touch.get());
    match event.event_kind() {
        Some(Kind::Key) if !event.is_event_echo()? => {
            let pressed = event.is_event_pressed()?;
            for (i, name) in ["keycode", "physical_keycode", "key_label"]
                .iter()
                .enumerate()
            {
                let code = event.event_int(name)?;
                INPUT.with(|input| {
                    let mut keys = input.keys[i].borrow_mut();
                    match pressed {
                        _ if code == 0 => false,
                        true => keys.insert(code),
                        false => keys.remove(&code),
                    }
                });
            }
        }
        Some(Kind::MouseButton) => {
            let button = event.event_int("button_index")?;
            let (mask, pressed) = (button_mask(button), event.is_event_pressed()?);
            let at = event.event_vector("global_position")?;
            INPUT.with(|input| {
                let held = input.buttons.get();
                input
                    .buttons
                    .set(if pressed { held | mask } else { held & !mask });
                input.mouse.set(at);
            });
            if emulates_touch && button == LEFT {
                let touch = derived(
                    "InputEventScreenTouch",
                    event,
                    &[
                        ("canceled", "canceled"),
                        ("position", "position"),
                        ("double_tap", "double_click"),
                    ],
                )?;
                touch.keep_property("pressed", Value::Bool(pressed));
                window::receive(&touch)?;
            }
        }
        Some(Kind::MouseMotion) => {
            let at = event.event_vector("global_position")?;
            let moves = vectors(MOVES)?;
            INPUT.with(|input| {
                input.mouse.set(at);
                let mut track = input.mouse_track.get();
                track.update(moves);
                input.mouse_track.set(track);
            });
            if emulates_touch && event.event_int("button_mask")? & LEFT != 0 {
                let drag = derived(
                    "InputEventScreenDrag",
                    event,
                    &[
                        ("position", "global_position"),
                        ("relative", "relative"),
                        ("screen_relative", "screen_relative"),
                        ("tilt", "tilt"),
                        ("pen_inverted", "pen_inverted"),
                        ("pressure", "pressure"),
                    ],
                )?;
                for (name, velocity) in VELOCITIES.iter().zip(mouse_velocity()) {
                    drag.keep_property(name, space::vector2(velocity));
                }
                window::receive(&drag)?;
            }
        }
        Some(Kind::ScreenTouch) => {
            let (finger, pressed) = (event.event_int("index")?, event.is_event_pressed()?);
            let moves_mouse = INPUT.with(|input| {
                let mut tracks = input.touch_tracks.borrow_mut();
                match pressed {
                    true => tracks.insert(finger, Track::new()),
                    false => tracks.remove(&finger),
                };
                let (from, to) = match pressed {
                    true => (None, Some(finger)),
                    false => (Some(finger), None),
                };
                let moves = emulates_mouse && input.finger.get() == from;
                if moves {
                    input.finger.set(to);
                }
                moves
            });
            if moves_mouse {
                let click = derived(
                    "InputEventMouseButton",
                    event,
                    &[
                        ("position", "position"),
                        ("global_position", "position"),
                        ("canceled", "canceled"),
                        ("double_click", "double_tap"),
                    ],
                )?;
                let held = INPUT.with(|input| input.buttons.get());
                let mask = if pressed { held | LEFT } else { held & !LEFT };
                click.keep_property("pressed", Value::Bool(pressed));
                click.keep_property("button_index", Value::Int(LEFT));
                click.keep_property("button_mask", Value::Int(mask));
                deliver(&click, true)?;
            }
        }
        Some(Kind::ScreenDrag) => {
            let finger = event.event_int("index")?;
            let moves = vectors(MOVES)?;
            let velocity = INPUT.with(|input| {
                let mut tracks = input.touch_tracks.borrow_mut();
                let track = tracks.entry(finger).or_insert_with(Track::new);
                track.update(moves);
                track.velocity
            });
            for (name, velocity) in VELOCITIES.iter().zip(velocity) {
                event.keep_property(name, space::vector2(velocity));
            }
            if emulates_mouse && INPUT.with(|input| input.finger.get()) == Some(finger) {
                let motion = derived(
                    "InputEventMouseMotion",
                    event,
                    &[
                        ("tilt", "tilt"),
                        ("pen_inverted", "pen_inverted"),
                        ("pressure", "pressure"),
                        ("position", "position"),
                        ("global_position", "position"),
                        ("relative", "relative"),
                        ("screen_relative", "screen_relative"),
                        ("velocity", "velocity"),
                        ("screen_velocity", "screen_velocity"),
                    ],
                )?;
                let held = INPUT.with(|input| input.buttons.get());
                motion.keep_property("button_mask", Value::Int(held));
                deliver(&motion, true)?;
            }
        }
        Some(Kind::JoypadButton) => {
            let button = (event.event_int("device")?, event.event_int("button_index")?);
            let pressed = event.is_event_pressed()?;
            INPUT.with(|input| match pressed {
                true => input.joy_buttons.borrow_mut().insert(button),
                false => input.joy_buttons.borrow_mut().remove(&button),
            });
        }
        Some(Kind::JoypadMotion) => {
            let axis = (event.event_int("device")?, event.event_int("axis")?);
            let value = event.event_float("axis_value")?;
            INPUT.with(|input| input.joy_axes.borrow_mut().insert(axis, value));
        }
        _ => {}
    }
    // Godot gives a gesture twice.
    if event.is_native("InputEventGesture") {
        window::receive(event)?;
    }
    let names = ACTIONS.with(|a| a.borrow().keys().cloned().collect::<Vec<_>>());
    for name in names {
        let Some((i, status)) = find_status(event, &name, false)? else {
            continue;
        };
        if i >= MOST_EVENTS {
            let why = format!(
                "Input singleton does not support more than {MOST_EVENTS} events assigned to an \
                 action."
            );
            return failed("event_index >= (int)MAX_EVENT", &why);
        }
        let device = event.event_int("device")?;
        let exact = find_status(event, &name, true)?.is_some();
        let events = events_of(&name).len();
        let now = Change::now(event.show_id());
        let is_joypad = matches!(
            event.event_kind(),
            Some(Kind::JoypadButton | Kind::JoypadMotion)
        );
        INPUT.with(|input| {
            input.change(&name, |state| {
                state.devices.insert((device, i), (status, is_joypad));
                if !status.pressed {
                    state.called = None;
                }
                state.exact = exact;
                let was_pressed = state.cache.pressed;
                state.refresh(events);
                match (was_pressed, state.cache.pressed) {
                    (false, true) => state.pressed = now,
                    (true, false) => state.released = now,
                    _ => {}
                }
            });
        });
    }
    window::receive(event)
}

fn mouse_velocity() -> [V2; 2] {
    INPUT.with(|input| {
        let mut track = input.mouse_track.get();
        track.update(Default::default());
        input.mouse_track.set(track);
        track.velocity
    })
}
pub fn mouse_position() -> V2 {
    INPUT.with(|input| input.mouse.get())
}

// ---- What scripts use ----

pub fn property(name: &str) -> Option<Value> {
    INPUT.with(|input| {
        Some(Value::Bool(match name {
            "mouse_mode" => return Some(Value::Int(input.wanted.get().mode)),
            "use_accumulated_input" => input.accumulates.get(),
            "emulate_mouse_from_touch" => input.mouse_from_touch.get(),
            "emulate_touch_from_mouse" => input.touch_from_mouse.get(),
            "ignore_joypad_on_unfocused_application" => input.ignores_joypads.get(),
            _ => return None,
        }))
    })
}
pub fn set_property(name: &str, value: &Value) -> Result<bool> {
    let is_known = INPUT.with(|input| {
        let cell = match name {
            "mouse_mode" => {
                let mode = value.to_int()?;
                // Without a window, the mode stays as it is.
                if in_range(mode, "p_mode", MOUSE_MODES, "MouseMode::MOUSE_MODE_MAX")
                    && let Some(size) = window::shown()
                {
                    let mouse = input.wanted.get();
                    if mode == CAPTURED && mouse.mode != mode {
                        input.mouse.set(size.map(|v| (v / 2) as f32));
                    }
                    input.wanted.set(Mouse { mode, ..mouse });
                }
                return anyhow::Ok(true);
            }
            "use_accumulated_input" => &input.accumulates,
            "emulate_mouse_from_touch" => &input.mouse_from_touch,
            "emulate_touch_from_mouse" => &input.touch_from_mouse,
            "ignore_joypad_on_unfocused_application" => &input.ignores_joypads,
            _ => return Ok(false),
        };
        cell.set(value.truthy());
        Ok(true)
    })?;
    // `set_ignore_joypad_on_unfocused_application`
    if name == "ignore_joypad_on_unfocused_application" && value.truthy() {
        release_pressed()?;
    }
    Ok(is_known)
}
/// `ERR_FAIL_INDEX`.
fn in_range(index: i64, name: &str, size: i64, size_name: &str) -> bool {
    let fits = (0..size).contains(&index);
    if !fits {
        let why = format!("Index {name} = {index} is out of bounds ({size_name} = {size}).");
        report(&why, "");
    }
    fits
}

pub fn call(method: &str, args: &[Value]) -> Result<Option<Value>> {
    if let Some(result) = call_action(method, args)? {
        return Ok(Some(result));
    }
    if let Some(result) = call_joypad(method, args)? {
        return Ok(Some(result));
    }
    let key = |i: usize, code: &Value| -> Result<Value> {
        let code = code.to_int()?;
        Ok(Value::Bool(
            INPUT.with(|input| input.keys[i].borrow().contains(&code)),
        ))
    };
    Ok(Some(match (method, args) {
        ("is_anything_pressed", []) => Value::Bool(INPUT.with(|input| {
            !input.keys[0].borrow().is_empty()
                || !input.joy_buttons.borrow().is_empty()
                || input.buttons.get() != 0
                || input.actions.borrow().values().any(|a| a.cache.pressed)
        })),
        ("is_key_pressed", [code]) => key(0, code)?,
        ("is_physical_key_pressed", [code]) => key(1, code)?,
        ("is_key_label_pressed", [code]) => key(2, code)?,
        ("is_mouse_button_pressed", [button]) => {
            let mask = button_mask(button.to_int()?);
            Value::Bool(INPUT.with(|input| input.buttons.get()) & mask != 0)
        }
        ("get_mouse_button_mask", []) => Value::Int(INPUT.with(|input| input.buttons.get())),
        ("get_last_mouse_velocity", []) => space::vector2(mouse_velocity()[0]),
        ("get_last_mouse_screen_velocity", []) => space::vector2(mouse_velocity()[1]),
        ("parse_input_event", [event]) => {
            if let Some(event) = required(event, "p_event", "") {
                parse(event)?;
            }
            Value::Nil
        }
        ("flush_buffered_events", []) => {
            flush()?;
            Value::Nil
        }
        ("warp_mouse", [at]) => {
            if window::shown().is_some() {
                let at = space::to_vector2(at)?;
                INPUT.with(|input| input.warp.set(Some(at)));
            }
            Value::Nil
        }
        ("get_current_cursor_shape", []) => Value::Int(match window::shown() {
            Some(_) => INPUT.with(|input| input.wanted.get().cursor),
            None => 0,
        }),
        ("set_default_cursor_shape", shape) => {
            let shape = shape.first().map_or(Ok(0), Value::to_int)?;
            let mouse = INPUT.with(|input| input.wanted.get());
            if mouse.cursor != shape {
                let cursor = shape;
                INPUT.with(|input| input.wanted.set(Mouse { cursor, ..mouse }));
                let motion = Obj::new("InputEventMouseMotion", None);
                let at = space::vector2(mouse_position());
                motion.keep_property("position", at.clone());
                motion.keep_property("global_position", at);
                motion.keep_property("device", Value::Int(INTERNAL));
                parse(&motion)?;
            }
            Value::Nil
        }
        ("set_custom_mouse_cursor", [_, rest @ ..]) => {
            let shape = rest.first().map_or(Ok(0), Value::to_int)?;
            if in_range(shape, "p_shape", CURSORS, "CursorShape::CURSOR_MAX") {
                window::needs_none("another image of the mouse cursor")?;
            }
            Value::Nil
        }
        // Computers don't vibrate.
        ("vibrate_handheld", _) => Value::Nil,
        (
            "get_gravity"
            | "get_accelerometer"
            | "get_magnetometer"
            | "get_gyroscope"
            | "get_device_orientation",
            [],
        ) => {
            let sensor = method.trim_start_matches("get_");
            let value = INPUT.with(|input| input.sensors.borrow().get(sensor).cloned());
            value.unwrap_or_else(|| match sensor {
                "device_orientation" => math(T::Quaternion, [0., 0., 0., 1.]),
                _ => space::vector3([0.; 3]),
            })
        }
        ("set_gravity", [value]) => sense("gravity", value),
        ("set_accelerometer", [value]) => sense("accelerometer", value),
        ("set_magnetometer", [value]) => sense("magnetometer", value),
        ("set_gyroscope", [value]) => sense("gyroscope", value),
        ("set_device_orientation", [value]) => sense("device_orientation", value),
        _ => return Ok(None),
    }))
}
fn sense(sensor: &'static str, value: &Value) -> Value {
    INPUT.with(|input| input.sensors.borrow_mut().insert(sensor, value.clone()));
    Value::Nil
}

/// What scripts ask of actions.
fn call_action(method: &str, args: &[Value]) -> Result<Option<Value>> {
    let by_event = method.ends_with("_by_event");
    let exact = args
        .get(1 + usize::from(by_event))
        .is_some_and(Value::truthy);
    let known = |name: &Value, returning: &str| -> Result<Option<Rc<str>>> {
        let name = name.to_text()?;
        match has_action(&name) {
            true => Ok(Some(name)),
            false => unknown(None, returning, &name),
        }
    };
    let strength = |name: &Value, exact: bool, raw: bool| -> Result<f32> {
        let Some(name) = known(name, " Returning: 0.0")? else {
            return Ok(0.);
        };
        Ok(INPUT.with(|input| {
            let actions = input.actions.borrow();
            match actions.get(&name) {
                Some(state) if !exact || state.exact => match raw {
                    true => state.cache.raw,
                    false => state.cache.strength,
                },
                _ => 0.,
            }
        }))
    };
    Ok(Some(match (method, args) {
        ("is_action_pressed", [name, ..]) => {
            let Some(name) = known(name, " Returning: false")? else {
                return Ok(Some(Value::Bool(false)));
            };
            Value::Bool(INPUT.with(|input| {
                let actions = input.actions.borrow();
                let state = actions.get(&name);
                state.is_some_and(|state| state.cache.pressed && (!exact || state.exact))
            }))
        }
        (
            "is_action_just_pressed"
            | "is_action_just_released"
            | "is_action_just_pressed_by_event"
            | "is_action_just_released_by_event",
            [name, rest @ ..],
        ) => {
            let no = Ok(Some(Value::Bool(false)));
            let Some(name) = known(name, " Returning: false")? else {
                return no;
            };
            let event = match rest.first().filter(|_| by_event) {
                Some(event) => match required(event, "p_event", "") {
                    Some(event) => Some(event.show_id()),
                    None => return no,
                },
                None => None,
            };
            let presses = method.contains("pressed");
            Value::Bool(INPUT.with(|input| {
                let actions = input.actions.borrow();
                let Some(state) = actions.get(&name) else {
                    return false;
                };
                let change = if presses {
                    state.pressed
                } else {
                    state.released
                };
                (!exact || state.exact)
                    && event.is_none_or(|event| event == change.event)
                    && (!input.legacy.get() || state.cache.pressed == presses)
                    && change.is_now()
            }))
        }
        ("get_action_strength", [name, ..]) => Value::Float(strength(name, exact, false)?.into()),
        ("get_action_raw_strength", [name, ..]) => {
            Value::Float(strength(name, exact, true)?.into())
        }
        ("get_axis", [negative, positive]) => {
            let positive = strength(positive, false, false)?;
            Value::Float((positive - strength(negative, false, false)?).into())
        }
        ("get_vector", [left, right, up, down, rest @ ..]) => {
            let raw = |name| strength(name, false, true);
            let x = raw(right)? - raw(left)?;
            let y = raw(down)? - raw(up)?;
            let mut deadzone = rest.first().map_or(Ok(-1.), Value::to_float)? as f32;
            if deadzone < 0. {
                let mut sum = 0.;
                for name in [right, left, down, up] {
                    if let Some(name) = known(name, " Returning: 0.0f")? {
                        sum += action(&name, |action| action.deadzone).unwrap_or_default();
                    }
                }
                deadzone = 0.25 * sum;
            }
            let length = (x * x + y * y).sqrt();
            space::vector2(if length <= deadzone {
                [0.; 2]
            } else if length > 1. {
                [x / length, y / length]
            } else {
                let by = (length - deadzone) / (1. - deadzone) / length;
                [x * by, y * by]
            })
        }
        ("action_press", [name, rest @ ..]) => {
            if let Some(name) = known(name, "")? {
                press(&name, rest.first().map_or(Ok(1.), Value::to_float)? as f32);
            }
            Value::Nil
        }
        ("action_release", [name]) => {
            if let Some(name) = known(name, "")? {
                release(&name);
            }
            Value::Nil
        }
        _ => return Ok(None),
    }))
}

/// What scripts ask of joypads, when there are none.
fn call_joypad(method: &str, args: &[Value]) -> Result<Option<Value>> {
    if method == "get_connected_joypads" {
        return Ok(Some(array(vec![])));
    }
    let (Some(device), true) = (args.first(), method.contains("joy")) else {
        return Ok(None);
    };
    let Ok(device) = device.to_int() else {
        // A mapping, which only a joypad would use.
        return Ok(None);
    };
    let vibration = || INPUT.with(|input| input.vibrations.borrow().get(&device).copied());
    let named = |value: Value, returning: &str| -> Result<Value> {
        match INPUT.with(|input| input.joypads.borrow().contains(&device)) {
            true => Ok(value),
            false => refused(
                value,
                &format!("Condition \"!joy_names.has(p_device)\" is true. Returning: {returning}"),
                "",
            ),
        }
    };
    Ok(Some(match (method, &args[1..]) {
        ("is_joy_button_pressed", [button]) => {
            let button = (device, button.to_int()?);
            Value::Bool(INPUT.with(|input| input.joy_buttons.borrow().contains(&button)))
        }
        ("get_joy_axis", [axis]) => {
            let axis = (device, axis.to_int()?);
            let value = INPUT.with(|input| input.joy_axes.borrow().get(&axis).copied());
            Value::Float(value.unwrap_or(0.).into())
        }
        ("get_joy_name", []) => {
            INPUT.with(|input| input.joypads.borrow_mut().insert(device));
            text("")
        }
        ("get_joy_guid", []) => named(text(""), "\"\"")?,
        ("get_joy_info", []) => named(Value::Dict(Dict::default().into()), "Dictionary()")?,
        ("get_joy_vibration_strength", []) => {
            let [weak, strong, _] = vibration().unwrap_or_default();
            space::vector2([weak, strong])
        }
        ("get_joy_vibration_duration", []) => {
            Value::Float(vibration().unwrap_or_default()[2].into())
        }
        ("start_joy_vibration", [weak, strong, rest @ ..]) => {
            let duration = rest.first().map_or(Ok(0.), Value::to_float)? as f32;
            let (weak, strong) = (weak.to_float()? as f32, strong.to_float()? as f32);
            if [weak, strong].iter().all(|v| (0. ..=1.).contains(v)) {
                let kept = [weak, strong, duration];
                INPUT.with(|input| input.vibrations.borrow_mut().insert(device, kept));
            }
            Value::Nil
        }
        ("stop_joy_vibration", []) => {
            INPUT.with(|input| input.vibrations.borrow_mut().insert(device, [0.; 3]));
            Value::Nil
        }
        (
            "is_joy_known"
            | "is_joy_vibrating"
            | "has_joy_vibration"
            | "has_joy_light"
            | "has_joy_motion_sensors"
            | "is_joy_motion_sensors_enabled"
            | "is_joy_motion_sensors_calibrated"
            | "is_joy_motion_sensors_calibrating"
            | "is_joy_motion_sensors_auto_calibration_enabled",
            [],
        ) => Value::Bool(false),
        ("get_joy_vibration_remaining_duration" | "get_joy_motion_sensors_rate", []) => {
            Value::Float(0.)
        }
        ("get_joy_num_touchpads", []) => Value::Int(0),
        ("get_joy_accelerometer" | "get_joy_gravity" | "get_joy_gyroscope", []) => {
            space::vector3([0.; 3])
        }
        ("get_joy_motion_sensors_calibration", []) => Value::Dict(Dict::default().into()),
        ("get_joy_touchpad_fingers", _) => packed_ints(T::PackedInt32Array, []),
        ("get_joy_touchpad_finger_position", [_, ..]) => space::vector2([-1.; 2]),
        ("get_joy_touchpad_finger_pressure", [_, ..]) => Value::Float(-1.),
        ("set_joy_light" | "set_joy_motion_sensors_enabled", [_])
        | (
            "start_joy_motion_sensors_calibration"
            | "stop_joy_motion_sensors_calibration"
            | "clear_joy_motion_sensors_calibration",
            [],
        )
        | (
            "set_joy_motion_sensors_calibration"
            | "set_joy_motion_sensors_auto_calibration_enabled",
            [_],
        ) => Value::Nil,
        _ => return Ok(None),
    }))
}

// ---- What the window of the system tells ----

fn modified(event: &Obj, modifiers: Modifiers) {
    for (name, held) in [
        ("shift_pressed", modifiers.shift),
        ("alt_pressed", modifiers.alt),
        ("ctrl_pressed", modifiers.ctrl),
        ("meta_pressed", modifiers.meta),
    ] {
        event.keep_property(name, Value::Bool(held));
    }
}
fn placed(event: &Obj, at: V2) {
    event.keep_property("position", space::vector2(at));
    event.keep_property("global_position", space::vector2(at));
}

pub fn receive(event: &Event) -> Result<()> {
    let event = match event {
        Event::Key(key) => {
            let event = Obj::new("InputEventKey", None);
            for (name, value) in [
                ("keycode", key.code),
                ("physical_keycode", key.place),
                ("key_label", key.label),
                ("unicode", key.unicode),
                ("location", key.location),
            ] {
                event.keep_property(name, Value::Int(value));
            }
            event.keep_property("pressed", Value::Bool(key.pressed));
            event.keep_property("echo", Value::Bool(key.echo));
            modified(&event, key.modifiers);
            event
        }
        Event::Button {
            button,
            pressed,
            double,
            mask,
            factor,
            at,
            modifiers,
        } => {
            let event = Obj::new("InputEventMouseButton", None);
            event.keep_property("button_index", Value::Int(*button));
            event.keep_property("button_mask", Value::Int(*mask));
            event.keep_property("pressed", Value::Bool(*pressed));
            event.keep_property("double_click", Value::Bool(*double));
            event.keep_property("factor", Value::Float((*factor).into()));
            placed(&event, *at);
            modified(&event, *modifiers);
            event
        }
        Event::Motion {
            at,
            by,
            mask,
            modifiers,
        } => {
            let event = Obj::new("InputEventMouseMotion", None);
            let pressure = if mask & LEFT != 0 { 1. } else { 0. };
            event.keep_property("button_mask", Value::Int(*mask));
            event.keep_property("pressure", Value::Float(pressure));
            placed(&event, *at);
            let velocity = match INPUT.with(|input| input.wanted.get().mode) {
                CAPTURED => [0.; 2],
                _ => mouse_velocity()[0],
            };
            for (name, value) in [
                ("relative", *by),
                ("screen_relative", *by),
                ("velocity", velocity),
                ("screen_velocity", velocity),
            ] {
                event.keep_property(name, space::vector2(value));
            }
            modified(&event, *modifiers);
            event
        }
        Event::Hover(is_over) => {
            if !is_over {
                flush()?;
            }
            return window::tell(if *is_over { MOUSE_ENTER } else { MOUSE_EXIT });
        }
        Event::Focus(is_focused) => {
            let (app, own, signal) = match is_focused {
                true => (APPLICATION_FOCUS_IN, WINDOW_FOCUS_IN, "focus_entered"),
                false => (APPLICATION_FOCUS_OUT, WINDOW_FOCUS_OUT, "focus_exited"),
            };
            let tree = vm::tree()?;
            tree.scene_tree().system_notification(app)?;
            window::tell(own)?;
            if *is_focused {
                raise_finger()?;
            }
            return tree.scene_tree().root.emit(signal, vec![]);
        }
        Event::Close => {
            let tree = vm::tree()?;
            window::tell(CLOSE_REQUEST)?;
            tree.scene_tree().close();
            return tree.scene_tree().root.emit("close_requested", vec![]);
        }
    };
    parse(&event)
}

/// What the project wants of the mouse, and where to move it.
pub fn wanted() -> (Mouse, Option<V2>) {
    INPUT.with(|input| (input.wanted.get(), input.warp.take()))
}

/// `SceneTree::_notification`, when the application gets or loses the focus.
pub fn focus(is_focused: bool) -> Result<()> {
    INPUT.with(|input| input.unfocused.set(!is_focused));
    release_pressed()
}
/// `release_pressed_events`. Does nothing in an application with the focus.
fn release_pressed() -> Result<()> {
    if !INPUT.with(|input| input.unfocused.get()) {
        return Ok(());
    }
    flush()?;
    let names = INPUT.with(|input| {
        input.keys.iter().for_each(|keys| keys.borrow_mut().clear());
        let with_joypads = input.ignores_joypads.get();
        if with_joypads {
            input.joy_buttons.borrow_mut().clear();
            input.joy_axes.borrow_mut().clear();
        }
        let actions = input.actions.borrow();
        let pressed = actions.iter().filter(|(name, state)| {
            let events = events_of(name).len();
            let mut others = state
                .devices
                .iter()
                .filter(|((_, i), (status, is_joypad))| {
                    *i <= events && !is_joypad && status.strength > 0.
                });
            state.cache.pressed && (with_joypads || others.next().is_some())
        });
        let names: Vec<_> = pressed.map(|(name, _)| name.clone()).collect();
        names
    });
    names.iter().for_each(|name| release(name));
    Ok(())
}

/// `ensure_touch_mouse_raised`.
fn raise_finger() -> Result<()> {
    if INPUT.with(|input| input.finger.take()).is_none() {
        return Ok(());
    }
    let click = Obj::new("InputEventMouseButton", None);
    click.keep_property("device", Value::Int(EMULATION));
    placed(&click, mouse_position());
    click.keep_property("button_index", Value::Int(LEFT));
    let held = INPUT.with(|input| input.buttons.get());
    click.keep_property("button_mask", Value::Int(held & !LEFT));
    deliver(&click, true)
}
