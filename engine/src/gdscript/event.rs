//! `InputEvent`, its classes and `Shortcut`, as `input_event.cpp` and
//! `shortcut.cpp` have them.
use super::{
    faults::{failed, refused, report},
    input,
    keys::{self, ALT, CTRL, META, SHIFT},
    object::{Native, Obj},
    space::{self, Transform2},
    value::{Value, array, fixed, rtos, text},
    vm,
};
use anyhow::{Context, Result};

/// What an event is, whatever extends it.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Key,
    MouseButton,
    MouseMotion,
    JoypadMotion,
    JoypadButton,
    ScreenTouch,
    ScreenDrag,
    Action,
    Magnify,
    Pan,
    Midi,
    Shortcut,
    Other,
}

impl Kind {
    pub fn of(class: &str) -> Self {
        let known = [
            ("InputEventKey", Self::Key),
            ("InputEventMouseButton", Self::MouseButton),
            ("InputEventMouseMotion", Self::MouseMotion),
            ("InputEventJoypadMotion", Self::JoypadMotion),
            ("InputEventJoypadButton", Self::JoypadButton),
            ("InputEventScreenTouch", Self::ScreenTouch),
            ("InputEventScreenDrag", Self::ScreenDrag),
            ("InputEventAction", Self::Action),
            ("InputEventMagnifyGesture", Self::Magnify),
            ("InputEventPanGesture", Self::Pan),
            ("InputEventMIDI", Self::Midi),
            ("InputEventShortcut", Self::Shortcut),
        ];
        let found = known.iter().find(|(name, _)| vm::inherits(class, name));
        found.map_or(Self::Other, |(_, kind)| *kind)
    }
    pub fn is_mouse(self) -> bool {
        matches!(self, Self::MouseButton | Self::MouseMotion)
    }
}

/// Whether Control or Command is pressed, whichever the platform uses.
pub const REMAP: &str = "command_or_control_autoremap";

pub const EMULATION: i64 = -1;
/// Events of the engine itself, which scripts don't get.
pub const INTERNAL: i64 = -2;
const KEYBOARD: i64 = 16;
const MOUSE: i64 = 32;

/// From where a stick or a trigger counts as pressed.
const TOGGLE_DEADZONE: f32 = 0.5;
const JOY_AXES: i64 = 10;
const MODIFIERS: [(&str, i64, i64); 4] = [
    ("ctrl_pressed", CTRL, keys::KEY_CTRL),
    ("alt_pressed", ALT, keys::KEY_ALT),
    ("shift_pressed", SHIFT, keys::KEY_SHIFT),
    ("meta_pressed", META, keys::KEY_META),
];
const BUTTONS: [&str; 9] = [
    "Left Mouse Button",
    "Right Mouse Button",
    "Middle Mouse Button",
    "Mouse Wheel Up",
    "Mouse Wheel Down",
    "Mouse Wheel Left",
    "Mouse Wheel Right",
    "Mouse Thumb Button 1",
    "Mouse Thumb Button 2",
];
const AXES: [&str; JOY_AXES as usize] = [
    "Left Stick X-Axis, Joystick 0 X-Axis",
    "Left Stick Y-Axis, Joystick 0 Y-Axis",
    "Right Stick X-Axis, Joystick 1 X-Axis",
    "Right Stick Y-Axis, Joystick 1 Y-Axis",
    "Joystick 2 X-Axis, Left Trigger, Sony L2, Xbox LT",
    "Joystick 2 Y-Axis, Right Trigger, Sony R2, Xbox RT",
    "Joystick 3 X-Axis",
    "Joystick 3 Y-Axis",
    "Joystick 4 X-Axis",
    "Joystick 4 Y-Axis",
];
const JOY_BUTTONS: [&str; 21] = [
    "Bottom Action, Sony Cross, Xbox A, Nintendo B",
    "Right Action, Sony Circle, Xbox B, Nintendo A",
    "Left Action, Sony Square, Xbox X, Nintendo Y",
    "Top Action, Sony Triangle, Xbox Y, Nintendo X",
    "Back, Sony Select, Xbox Back, Nintendo -",
    "Guide, Sony PS, Xbox Home",
    "Start, Xbox Menu, Nintendo +",
    "Left Stick, Sony L3, Xbox L/LS",
    "Right Stick, Sony R3, Xbox R/RS",
    "Left Shoulder, Sony L1, Xbox LB",
    "Right Shoulder, Sony R1, Xbox RB",
    "D-pad Up",
    "D-pad Down",
    "D-pad Left",
    "D-pad Right",
    "Xbox Share, PS5 Microphone, Nintendo Capture",
    "Xbox Paddle 1",
    "Xbox Paddle 2",
    "Xbox Paddle 3",
    "Xbox Paddle 4",
    "PS4/5 Touchpad",
];

/// What an event does to an action.
#[derive(Clone, Copy)]
pub struct Status {
    pub pressed: bool,
    pub strength: f32,
    pub raw: f32,
}
impl Status {
    fn of(pressed: bool) -> Self {
        let strength = if pressed { 1. } else { 0. };
        Self {
            pressed,
            strength,
            raw: strength,
        }
    }
}

fn item(names: &[&'static str], index: i64) -> Option<&'static str> {
    usize::try_from(index)
        .ok()
        .and_then(|i| names.get(i))
        .copied()
}

/// What an argument holds, or nothing for a null.
pub fn given(value: &Value) -> Option<&Obj> {
    match value {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

// ---- Reading ----

impl Obj {
    /// Whether it is an event or a shortcut.
    pub fn is_input(&self) -> bool {
        self.event_kind().is_some() || self.is_native("Shortcut")
    }
    pub fn event_kind(&self) -> Option<Kind> {
        match self.native_data {
            Native::Event(kind) => Some(kind),
            _ => None,
        }
    }
    fn field(&self, name: &str) -> Result<Value> {
        match self.kept_property(name) {
            Some(value) => Ok(value),
            None => super::classdb::default_of(&self.native, name)?
                .with_context(|| format!("{} has no {name}", self.native)),
        }
    }
    pub fn event_int(&self, name: &str) -> Result<i64> {
        self.field(name)?.to_int()
    }
    pub fn event_flag(&self, name: &str) -> Result<bool> {
        Ok(self.field(name)?.truthy())
    }
    pub fn event_float(&self, name: &str) -> Result<f32> {
        Ok(self.field(name)?.to_float()? as f32)
    }
    pub fn event_vector(&self, name: &str) -> Result<[f32; 2]> {
        space::to_vector2(&self.field(name)?)
    }

    pub fn is_event_canceled(&self) -> Result<bool> {
        match self.event_kind() {
            Some(Kind::MouseButton | Kind::ScreenTouch) => self.event_flag("canceled"),
            _ => Ok(false),
        }
    }
    /// Whether it would be pressed, had it not been canceled.
    fn is_down(&self) -> Result<bool> {
        match self.event_kind() {
            Some(
                Kind::Key
                | Kind::MouseButton
                | Kind::JoypadButton
                | Kind::ScreenTouch
                | Kind::Action,
            ) => self.event_flag("pressed"),
            Some(Kind::JoypadMotion) => {
                Ok(self.event_float("axis_value")?.abs() >= TOGGLE_DEADZONE)
            }
            Some(Kind::Shortcut) => Ok(true),
            _ => Ok(false),
        }
    }
    pub fn is_event_pressed(&self) -> Result<bool> {
        Ok(self.is_down()? && !self.is_event_canceled()?)
    }
    pub fn is_event_echo(&self) -> Result<bool> {
        match self.event_kind() {
            Some(Kind::Key) => self.event_flag("echo"),
            _ => Ok(false),
        }
    }
    fn has_modifiers(&self) -> bool {
        matches!(
            self.event_kind(),
            Some(Kind::Key | Kind::MouseButton | Kind::MouseMotion | Kind::Magnify | Kind::Pan)
        ) || self.is_native("InputEventWithModifiers")
    }
    /// The modifiers that follow from others, and aren't saved.
    pub fn unsaved_modifiers(&self) -> Result<&'static [&'static str]> {
        Ok(match self.has_modifiers() {
            false => &[],
            true if self.event_flag(REMAP)? => &["ctrl_pressed", "meta_pressed"],
            true => &[REMAP],
        })
    }
    fn modifiers(&self) -> Result<i64> {
        let mut mask = 0;
        for (name, bit, _) in MODIFIERS {
            if self.event_flag(name)? {
                mask |= bit;
            }
        }
        Ok(mask)
    }

    /// `action_match`, for an event that belongs to an action.
    pub fn event_match(&self, event: &Self, exact: bool, deadzone: f32) -> Result<Option<Status>> {
        let Some(kind) = self.event_kind() else {
            return Ok(None);
        };
        if event.event_kind() != Some(kind) {
            return Ok(None);
        }
        let with_modifiers = || -> Result<bool> {
            let (own, other) = (self.modifiers()?, event.modifiers()?);
            let held = !event.is_event_pressed()? || own & other == own;
            Ok(held && (!exact || own == other))
        };
        let matches = match kind {
            Kind::Key => self.is_same_key(event)? && with_modifiers()?,
            Kind::MouseButton => self.has_same("button_index", event)? && with_modifiers()?,
            Kind::JoypadButton => self.has_same("button_index", event)?,
            Kind::Action => self.action()? == event.action()?,
            Kind::JoypadMotion => return self.axis_match(event, exact, deadzone),
            _ => false,
        };
        match matches {
            true => Ok(Some(Status::of(event.is_event_pressed()?))),
            false => Ok(None),
        }
    }
    fn axis_match(&self, event: &Self, exact: bool, deadzone: f32) -> Result<Option<Status>> {
        let (own, other) = (
            self.event_float("axis_value")?,
            event.event_float("axis_value")?,
        );
        let same_side = (own < 0.) == (other < 0.);
        if !self.has_same("axis", event)? || exact && !same_side {
            return Ok(None);
        }
        let same_side = same_side || other == 0.;
        let amount = other.abs();
        let pressed = same_side && amount >= deadzone;
        let strength = match pressed {
            true if deadzone == 1. => 1.,
            true => ((amount - deadzone) / (1. - deadzone)).clamp(0., 1.),
            false => 0.,
        };
        Ok(Some(Status {
            pressed,
            strength,
            raw: if same_side { amount } else { 0. },
        }))
    }
    fn has_same(&self, name: &str, other: &Self) -> Result<bool> {
        Ok(self.event_int(name)? == other.event_int(name)?)
    }
    /// The code, the place or the label decides, the first that the event has.
    fn is_same_key(&self, other: &Self) -> Result<bool> {
        if self.event_int("keycode")? != 0 {
            return self.has_same("keycode", other);
        }
        if self.event_int("physical_keycode")? != 0 {
            return Ok(self.has_same("physical_keycode", other)?
                && (self.event_int("location")? == 0 || self.has_same("location", other)?));
        }
        Ok(self.event_int("key_label")? != 0 && self.has_same("key_label", other)?)
    }
    pub fn action(&self) -> Result<std::rc::Rc<str>> {
        self.field("action")?.to_text()
    }

    /// `is_match`, for a shortcut or a script.
    fn is_match(&self, event: Option<&Self>, exact: bool) -> Result<bool> {
        let (Some(kind), Some(event)) = (self.event_kind(), event) else {
            return Ok(false);
        };
        if kind == Kind::Action {
            return Ok(input::status(event, &self.action()?, exact)?.is_some());
        }
        if event.event_kind() != Some(kind) {
            return Ok(false);
        }
        let same_modifiers =
            || -> Result<bool> { Ok(!exact || self.modifiers()? == event.modifiers()?) };
        Ok(match kind {
            Kind::Key => self.is_same_key(event)? && same_modifiers()?,
            Kind::MouseButton => self.has_same("button_index", event)? && same_modifiers()?,
            Kind::JoypadButton => self.has_same("button_index", event)?,
            Kind::JoypadMotion => {
                let is_negative =
                    |o: &Self| Ok::<_, anyhow::Error>(o.event_float("axis_value")? < 0.);
                self.has_same("axis", event)?
                    && (!exact || is_negative(self)? == is_negative(event)?)
            }
            _ => false,
        })
    }

    // ---- Writing ----

    /// Writes a property of an event or of a shortcut. Tells whether it has it.
    pub fn set_event_property(&self, name: &str, value: &Value) -> Result<bool> {
        // Godot keeps these in 32 bits.
        let value = match value {
            Value::Float(f) => Value::Float(f64::from(*f as f32)),
            Value::Int(i) if name == "unicode" => Value::Int(i64::from(*i as u32)),
            Value::Int(i) if name != "window_id" => Value::Int(i64::from(*i as i32)),
            value => value.clone(),
        };
        let told = match name {
            "events" => {
                let events = value.items().unwrap_or_default();
                let is_shortcut =
                    |v: &Value| given(v).is_some_and(|o| o.event_kind() == Some(Kind::Shortcut));
                if events.iter().any(is_shortcut) {
                    failed(
                        "ies.is_valid()",
                        "Cannot set a shortcut event to an instance of InputEventShortcut.",
                    )?;
                    return Ok(true);
                }
                true
            }
            "axis" if !(-1..=JOY_AXES).contains(&value.to_int()?) => {
                failed("p_axis < JoyAxis::INVALID || p_axis > JoyAxis::MAX", "")?;
                return Ok(true);
            }
            "strength" => {
                let strength = value.to_float()?.clamp(0., 1.);
                self.keep_property(name, Value::Float(strength));
                return Ok(true);
            }
            REMAP => {
                let on = value.truthy();
                if self.event_flag(name)? == on {
                    return Ok(true);
                }
                let mac = cfg!(target_os = "macos");
                self.keep_property(name, value);
                self.keep_property("ctrl_pressed", Value::Bool(on && !mac));
                self.keep_property("meta_pressed", Value::Bool(on && mac));
                self.emit("property_list_changed", vec![])?;
                self.emit("changed", vec![])?;
                return Ok(true);
            }
            "ctrl_pressed" | "meta_pressed" if self.event_flag(REMAP)? => {
                let key = if name.starts_with('c') {
                    "Control"
                } else {
                    "Meta"
                };
                let why = format!(
                    "Command or Control autoremapping is enabled, cannot set {key} directly!"
                );
                failed("command_or_control_autoremap", &why)?;
                return Ok(true);
            }
            "device" | "window_id" | "alt_pressed" | "shift_pressed" | "ctrl_pressed"
            | "meta_pressed" | "keycode" | "physical_keycode" | "key_label" | "unicode"
            | "location" | "echo" | "button_mask" | "button_index" | "axis_value" | "shortcut"
            | "axis" => true,
            "pressed" => self.event_kind() == Some(Kind::Key),
            _ => false,
        };
        self.keep_property(name, value);
        if told {
            self.emit("changed", vec![])?;
        }
        Ok(true)
    }

    /// `xformed_by`. An event without a position stays itself.
    pub fn transformed(&self, transform: &Transform2, offset: [f32; 2]) -> Result<Self> {
        let (class, points, vectors, same): (_, _, &[&str], &[&str]) = match self.event_kind() {
            Some(Kind::MouseButton) => (
                "InputEventMouseButton",
                "position",
                &[],
                &[
                    "global_position",
                    "button_mask",
                    "pressed",
                    "canceled",
                    "double_click",
                    "factor",
                    "button_index",
                ],
            ),
            Some(Kind::MouseMotion) => (
                "InputEventMouseMotion",
                "position",
                &["relative", "velocity"],
                &[
                    "pressure",
                    "pen_inverted",
                    "tilt",
                    "global_position",
                    "button_mask",
                    "screen_relative",
                    "screen_velocity",
                ],
            ),
            Some(Kind::ScreenTouch) => (
                "InputEventScreenTouch",
                "position",
                &[],
                &["index", "pressed", "canceled", "double_tap", "long_press"],
            ),
            Some(Kind::ScreenDrag) => (
                "InputEventScreenDrag",
                "position",
                &["relative", "velocity"],
                &[
                    "index",
                    "pressure",
                    "pen_inverted",
                    "tilt",
                    "screen_relative",
                    "screen_velocity",
                ],
            ),
            Some(Kind::Magnify) => ("InputEventMagnifyGesture", "position", &[], &["factor"]),
            Some(Kind::Pan) => ("InputEventPanGesture", "position", &[], &["delta"]),
            _ => return Ok(self.clone()),
        };
        let event = Self::new(class, None);
        let keep = |name: &str| -> Result<()> {
            event.keep_property(name, self.field(name)?);
            Ok(())
        };
        keep("device")?;
        keep("window_id")?;
        if self.has_modifiers() {
            MODIFIERS.iter().try_for_each(|(name, ..)| keep(name))?;
        }
        same.iter().try_for_each(|name| keep(name))?;
        for name in vectors {
            let vector = transform.basis(self.event_vector(name)?);
            event.keep_property(name, space::vector2(vector));
        }
        let [x, y] = self.event_vector(points)?;
        let moved = transform.apply([x + offset[0], y + offset[1]]);
        event.keep_property(points, space::vector2(moved));
        for (name, value) in self.metadata() {
            event.set_meta(&name, value)?;
        }
        Ok(event)
    }

    /// `accumulate`: adds a motion to the one before it.
    pub fn accumulate(&self, event: &Self) -> Result<bool> {
        let same: &[&str] = match self.event_kind() {
            Some(Kind::MouseMotion) => &[
                "window_id",
                "button_mask",
                "shift_pressed",
                "ctrl_pressed",
                "alt_pressed",
                "meta_pressed",
            ],
            Some(Kind::ScreenDrag) => &["index"],
            _ => return Ok(false),
        };
        if event.event_kind() != self.event_kind() {
            return Ok(false);
        }
        for name in same {
            if !self.field(name)?.same(&event.field(name)?) {
                return Ok(false);
            }
        }
        let taken: &[&str] = match self.event_kind() {
            Some(Kind::MouseMotion) => {
                &["position", "global_position", "velocity", "screen_velocity"]
            }
            _ => &["position", "velocity", "screen_velocity"],
        };
        for name in taken {
            self.keep_property(name, event.field(name)?);
        }
        for name in ["relative", "screen_relative"] {
            let ([x, y], [dx, dy]) = (self.event_vector(name)?, event.event_vector(name)?);
            self.keep_property(name, space::vector2([x + dx, y + dy]));
        }
        Ok(true)
    }

    // ---- Text ----

    fn modifiers_text(&self) -> Result<String> {
        let mut names = vec![];
        for (name, _, key) in MODIFIERS {
            if self.event_flag(name)? {
                names.push(keys::name(key));
            }
        }
        Ok(names.join("+"))
    }
    fn with_modifiers(&self, key: String) -> Result<String> {
        let modifiers = self.modifiers_text()?;
        Ok(match key.is_empty() || modifiers.is_empty() {
            true => key,
            false => format!("{modifiers}+{key}"),
        })
    }
    fn key_text(&self, name: &str) -> Result<String> {
        self.with_modifiers(match self.event_int(name)? {
            0 => "(unset)".into(),
            code => keys::show(code),
        })
    }
    fn location_text(&self) -> Result<&'static str> {
        Ok(match self.event_int("location")? {
            1 => "left",
            2 => "right",
            _ => "",
        })
    }

    /// `as_text`.
    pub fn event_text(&self) -> Result<String> {
        let part = |name: &str| self.field(name)?.show();
        let Some(kind) = self.event_kind() else {
            return Ok(String::new());
        };
        Ok(match kind {
            Kind::Key => {
                let code = self.event_int("keycode")?;
                let physical = self.event_int("physical_keycode")?;
                let label = self.event_int("key_label")?;
                self.with_modifiers(if code != 0 {
                    keys::show(code)
                } else if physical != 0 {
                    let kind = match physical & (1 << 22) {
                        0 => " - Physical",
                        _ => "",
                    };
                    keys::show(physical) + kind
                } else if label != 0 {
                    keys::show(label) + " - Unicode"
                } else {
                    "(unset)".into()
                })?
            }
            Kind::MouseButton => {
                let index = self.event_int("button_index")?;
                let button = match item(&BUTTONS, index - 1) {
                    Some(name) => name.into(),
                    None => format!("Button #{index}"),
                };
                let twice = match self.event_flag("double_click")? {
                    true => " (Double Click)",
                    false => "",
                };
                self.with_modifiers(button)? + twice
            }
            Kind::MouseMotion => format!(
                "Mouse motion at position ({}) with velocity ({})",
                part("position")?,
                part("velocity")?
            ),
            Kind::JoypadMotion => {
                let axis = self.event_int("axis")?;
                format!(
                    "Joypad Motion on Axis {axis} ({}) with Value {}",
                    item(&AXES, axis).unwrap_or("Unknown Joypad Axis"),
                    self.short("axis_value")?
                )
            }
            Kind::JoypadButton => {
                let index = self.event_int("button_index")?;
                let mut written = format!("Joypad Button {index}");
                if let Some(name) = item(&JOY_BUTTONS, index) {
                    written += &format!(" ({name})");
                }
                if self.event_float("pressure")? != 0. {
                    written += &format!(", Pressure: {}", part("pressure")?);
                }
                written
            }
            Kind::ScreenTouch => {
                let state = match (self.event_flag("canceled")?, self.event_flag("pressed")?) {
                    (true, _) => "canceled",
                    (_, true) => "touched",
                    _ => "released",
                };
                format!(
                    "Screen {state} at ({}) with {} touch points",
                    part("position")?,
                    part("index")?
                )
            }
            Kind::ScreenDrag => format!(
                "Screen dragged with {} touch points at position ({}) with velocity of ({})",
                part("index")?,
                part("position")?,
                part("velocity")?
            ),
            Kind::Action => match input::events_of(&self.action()?).first() {
                Some(event) => event.event_text()?,
                None => String::new(),
            },
            Kind::Magnify => format!(
                "Magnify Gesture at ({}) with factor {}",
                part("position")?,
                rtos(f64::from(self.event_float("factor")?))
            ),
            Kind::Pan => format!(
                "Pan Gesture at ({}) with delta ({})",
                part("position")?,
                part("delta")?
            ),
            Kind::Midi => format!(
                "MIDI Input on Channel={} Message={}",
                part("channel")?,
                part("message")?
            ),
            Kind::Shortcut => match self.shortcut_text()? {
                Some(shortcut) => format!("Input Event with Shortcut={shortcut}"),
                None => "None".into(),
            },
            Kind::Other if self.has_modifiers() => self.modifiers_text()?,
            Kind::Other => String::new(),
        })
    }
    /// The text of its shortcut. A missing one is an error.
    fn shortcut_text(&self) -> Result<Option<String>> {
        match given(&self.field("shortcut")?) {
            Some(shortcut) => shortcut.first_event_text().map(Some),
            None => refused(
                None,
                "Condition \"shortcut.is_null()\" is true. Returning: \"None\"",
                "",
            ),
        }
    }
    /// A number with two decimals.
    fn short(&self, name: &str) -> Result<String> {
        Ok(fixed(f64::from(self.event_float(name)?), 2))
    }

    /// `_to_string`, or nothing for an event that has none of its own.
    pub fn show_event(&self) -> Result<Option<String>> {
        let part = |name: &str| self.field(name)?.show();
        let modifiers = || -> Result<String> {
            let modifiers = self.modifiers_text()?;
            Ok(match modifiers.is_empty() {
                true => "none".into(),
                false => modifiers,
            })
        };
        let Some(kind) = self.event_kind() else {
            return Ok(None);
        };
        let shown = match kind {
            Kind::Key => {
                let code = self.event_int("keycode")?;
                let physical = self.event_int("physical_keycode")?;
                let unicode = self.event_int("unicode")?;
                let key = if code == 0 && physical == 0 && unicode != 0 {
                    let written = char::from_u32(unicode as u32).unwrap_or('\u{fffd}');
                    format!("U+{unicode:x} ({written})")
                } else if code != 0 || physical != 0 {
                    let code = if code != 0 { code } else { physical };
                    format!("{code} ({})", keys::show(code))
                } else {
                    "(unset)".into()
                };
                let location = match self.location_text()? {
                    "" => "unspecified",
                    location => location,
                };
                format!(
                    "keycode={key}, mods={}, physical={}, location={location}, pressed={}, echo={}",
                    modifiers()?,
                    code == 0 && physical != 0,
                    self.is_event_pressed()?,
                    part("echo")?
                )
            }
            Kind::MouseButton => format!(
                "button_index={}, mods={}, pressed={}, canceled={}, position=({}), \
                 button_mask={}, double_click={}",
                part("button_index")?,
                modifiers()?,
                self.is_event_pressed()?,
                part("canceled")?,
                part("position")?,
                part("button_mask")?,
                part("double_click")?
            ),
            Kind::MouseMotion => {
                let mask = self.event_int("button_mask")?;
                let mut buttons = mask.to_string();
                for button in [0, 2, 1, 7, 8] {
                    if mask & (1 << button) != 0 {
                        buttons += &format!(" ({})", BUTTONS[button]);
                    }
                }
                format!(
                    "button_mask={buttons}, position=({}), relative=({}), velocity=({}), \
                     pressure={}, tilt=({}), pen_inverted=({})",
                    part("position")?,
                    part("relative")?,
                    part("velocity")?,
                    self.short("pressure")?,
                    part("tilt")?,
                    part("pen_inverted")?
                )
            }
            Kind::JoypadMotion => format!(
                "axis={}, axis_value={}",
                part("axis")?,
                self.short("axis_value")?
            ),
            Kind::JoypadButton => format!(
                "button_index={}, pressed={}, pressure={}",
                part("button_index")?,
                part("pressed")?,
                self.short("pressure")?
            ),
            Kind::ScreenTouch => format!(
                "index={}, pressed={}, canceled={}, position=({}), double_tap={} long_press={}",
                part("index")?,
                part("pressed")?,
                part("canceled")?,
                part("position")?,
                part("double_tap")?,
                part("long_press")?
            ),
            Kind::ScreenDrag => format!(
                "index={}, position=({}), relative=({}), velocity=({}), pressure={}, tilt=({}), \
                 pen_inverted=({})",
                part("index")?,
                part("position")?,
                part("relative")?,
                part("velocity")?,
                self.short("pressure")?,
                part("tilt")?,
                part("pen_inverted")?
            ),
            Kind::Action => format!(
                "action=\"{}\", pressed={}",
                self.action()?,
                part("pressed")?
            ),
            Kind::Magnify => format!(
                "factor={}, position=({})",
                self.short("factor")?,
                part("position")?
            ),
            Kind::Pan => format!(
                "delta=({}), position=({})",
                part("delta")?,
                part("position")?
            ),
            Kind::Midi => {
                let (title, names): (_, &[&str]) = match self.event_int("message")? {
                    8 => ("Note Off: ", &["channel", "pitch", "velocity"]),
                    9 => ("Note On: ", &["channel", "pitch", "velocity"]),
                    11 => (
                        "Control Change: ",
                        &["channel", "controller_number", "controller_value"],
                    ),
                    13 => ("Channel Pressure: ", &["channel", "pressure"]),
                    14 => ("Pitch Bend: ", &["channel", "pitch"]),
                    _ => (
                        "",
                        &[
                            "channel",
                            "message",
                            "pitch",
                            "velocity",
                            "pressure",
                            "controller_number",
                            "controller_value",
                            "instrument",
                        ],
                    ),
                };
                let parts = names
                    .iter()
                    .map(|name| Ok(format!("{name}={}", part(name)?)))
                    .collect::<Result<Vec<_>>>()?;
                format!("{title}{}", parts.join(", "))
            }
            Kind::Shortcut => match self.shortcut_text()? {
                Some(shortcut) => format!("shortcut={shortcut}"),
                None => return Ok(Some("None".into())),
            },
            Kind::Other if self.has_modifiers() => return self.modifiers_text().map(Some),
            Kind::Other => return Ok(None),
        };
        let class = match kind {
            Kind::Key => "InputEventKey",
            Kind::MouseButton => "InputEventMouseButton",
            Kind::MouseMotion => "InputEventMouseMotion",
            Kind::JoypadMotion => "InputEventJoypadMotion",
            Kind::JoypadButton => "InputEventJoypadButton",
            Kind::ScreenTouch => "InputEventScreenTouch",
            Kind::ScreenDrag => "InputEventScreenDrag",
            Kind::Action => "InputEventAction",
            Kind::Magnify => "InputEventMagnifyGesture",
            Kind::Pan => "InputEventPanGesture",
            Kind::Midi => "InputEventMIDI",
            Kind::Shortcut | Kind::Other => "InputEventShortcut",
        };
        Ok(Some(format!("{class}: {shown}")))
    }

    // ---- Calls ----

    /// The methods of an event. `None` when it is the accessor of a property.
    pub fn call_event(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let flag = |i: usize, default: bool| args.get(i).map_or(default, Value::truthy);
        let event = || args.first().and_then(given);
        Ok(Some(match (name, args) {
            ("is_action", [action, ..]) => {
                let found = input::status(self, &action.to_text()?, flag(1, false))?;
                Value::Bool(found.is_some())
            }
            ("is_action_pressed", [action, ..]) => {
                let found = input::status(self, &action.to_text()?, flag(2, false))?;
                let pressed = found.is_some_and(|found| found.pressed);
                Value::Bool(pressed && (flag(1, false) || !self.is_event_echo()?))
            }
            ("is_action_released", [action, ..]) => {
                let found = input::status(self, &action.to_text()?, flag(1, false))?;
                Value::Bool(found.is_some_and(|found| !found.pressed))
            }
            ("get_action_strength", [action, ..]) => {
                let found = input::status(self, &action.to_text()?, flag(1, false))?;
                Value::Float(found.map_or(0., |found| f64::from(found.strength)))
            }
            ("is_canceled", []) => Value::Bool(self.is_event_canceled()?),
            ("is_pressed", []) => Value::Bool(self.is_event_pressed()?),
            ("is_released", []) => Value::Bool(!self.is_down()? && !self.is_event_canceled()?),
            ("is_echo", []) => Value::Bool(self.is_event_echo()?),
            ("as_text", []) => text(self.event_text()?),
            ("is_match", [_, ..]) => Value::Bool(self.is_match(event(), flag(1, true))?),
            ("is_action_type", []) => Value::Bool(matches!(
                self.event_kind(),
                Some(
                    Kind::Key
                        | Kind::MouseButton
                        | Kind::JoypadMotion
                        | Kind::JoypadButton
                        | Kind::Action
                )
            )),
            ("accumulate", [_]) => Value::Bool(match event() {
                Some(event) => self.accumulate(event)?,
                None => false,
            }),
            ("xformed_by", [transform, offset @ ..]) => {
                let offset = offset.first().map_or(Ok([0.; 2]), space::to_vector2)?;
                let transform = Transform2::from_value(transform)?;
                Value::Object(self.transformed(&transform, offset)?)
            }
            ("is_command_or_control_pressed", []) => {
                let key = match cfg!(target_os = "macos") {
                    true => "meta_pressed",
                    false => "ctrl_pressed",
                };
                Value::Bool(self.event_flag(key)?)
            }
            ("get_modifiers_mask", []) => Value::Int(self.modifiers()?),
            ("get_keycode_with_modifiers", []) => {
                Value::Int(self.event_int("keycode")? | self.modifiers()?)
            }
            ("get_physical_keycode_with_modifiers", []) => {
                Value::Int(self.event_int("physical_keycode")? | self.modifiers()?)
            }
            ("get_key_label_with_modifiers", []) => {
                Value::Int(self.event_int("key_label")? | self.modifiers()?)
            }
            ("as_text_keycode", []) => text(self.key_text("keycode")?),
            ("as_text_physical_keycode", []) => text(self.key_text("physical_keycode")?),
            ("as_text_key_label", []) => text(self.key_text("key_label")?),
            ("as_text_location", []) => text(self.location_text()?),
            _ => return Ok(None),
        }))
    }

    /// Gives an event of an old project the device that it has today.
    pub fn use_known_device(&self) -> Result<()> {
        let device = match self.event_kind() {
            Some(Kind::Key) => KEYBOARD,
            Some(Kind::MouseButton | Kind::MouseMotion) => MOUSE,
            _ => return Ok(()),
        };
        match self.event_int("device")? {
            0 => self
                .set_event_property("device", &Value::Int(device))
                .map(|_| ()),
            _ => Ok(()),
        }
    }

    // ---- Shortcuts ----

    /// The events of a shortcut: its own array, which scripts can change.
    pub fn shortcut_events(&self) -> Value {
        self.kept_property("events").unwrap_or_else(|| {
            let events = array(vec![]);
            self.keep_property("events", events.clone());
            events
        })
    }
    fn first_event_text(&self) -> Result<String> {
        let events = self.shortcut_events().items().unwrap_or_default();
        let first = events.iter().find_map(given);
        first.map_or(Ok("None".into()), Self::event_text)
    }
    pub fn call_shortcut(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let events = || self.shortcut_events().items().unwrap_or_default();
        Ok(Some(match (name, args) {
            ("has_valid_event", []) => Value::Bool(events().iter().any(|v| given(v).is_some())),
            ("get_as_text", []) => text(self.first_event_text()?),
            ("matches_event", [event]) => {
                let event = given(event);
                if let Some(event) = event.filter(|e| e.event_kind() == Some(Kind::Shortcut))
                    && given(&event.field("shortcut")?).is_some_and(|o| o.is(self))
                {
                    return Ok(Some(Value::Bool(true)));
                }
                for own in events().iter().filter_map(given) {
                    if own.is_match(event, true)? {
                        return Ok(Some(Value::Bool(true)));
                    }
                }
                Value::Bool(false)
            }
            _ => return Ok(None),
        }))
    }
}

/// An event that a method needs. `None` once the missing one is reported.
pub fn required<'a>(value: &'a Value, name: &str, why: &str) -> Option<&'a Obj> {
    let found = given(value);
    if found.is_none() {
        report(&format!("Required object \"{name}\" is null."), why);
    }
    found
}
