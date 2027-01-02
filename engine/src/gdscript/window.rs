//! The root window: its size, how the project's own size fits in it, and how
//! it gives events to nodes, as `window.cpp` and `viewport.cpp` have them.
use super::{
    event::{INTERNAL, Kind, required},
    faults::{failed, refused},
    input,
    object::Obj,
    settings,
    space::{self, Transform2, V2},
    value::{Value, math},
    vm,
};
use anyhow::{Result, ensure};
use gdanalyzer::types::VariantType as T;
use std::cell::Cell;

/// The size of the window that isn't there.
const HEADLESS: [i64; 2] = [64, 64];

thread_local! {
    /// The size of the window on the screen.
    static SHOWN: Cell<Option<[i64; 2]>> = const { Cell::new(None) };
}
/// Says that the project runs in a window.
pub fn show(size: [i64; 2]) {
    SHOWN.set(Some(size));
}
/// The size of the window on the screen, if there is one.
pub fn shown() -> Option<[i64; 2]> {
    SHOWN.get()
}
/// For what does nothing without a window, and is unsupported with one.
pub fn needs_none(what: &str) -> Result<()> {
    ensure!(SHOWN.get().is_none(), "{what} is unsupported with a window");
    Ok(())
}

pub struct Window {
    size: [i64; 2],
    /// From what the project draws to the pixels of the window.
    transform: Transform2,
    stretch: Transform2,
    visible: V2,
    handled: Cell<bool>,
    disabled: Cell<bool>,
    locally: Cell<bool>,
    shortcut: Cell<bool>,
}

fn floor(v: V2) -> V2 {
    v.map(f32::floor)
}
fn divided(a: V2, b: V2) -> V2 {
    [a[0] / b[0], a[1] / b[1]]
}
/// `Math::is_equal_approx`.
fn is_near(a: f32, b: f32) -> bool {
    a == b || (a - b).abs() < (0.00001 * a.abs()).max(0.00001)
}

impl Window {
    /// `Window::_update_viewport_size`.
    pub fn new() -> Result<Self> {
        let size = SHOWN.get().unwrap_or(HEADLESS);
        let full = size.map(|v| v as f32);
        let project = [
            settings::int("display/window/size/viewport_width")? as f32,
            settings::int("display/window/size/viewport_height")? as f32,
        ];
        let mode = settings::string("display/window/stretch/mode")?;
        let aspect = settings::string("display/window/stretch/aspect")?;
        let is_integer = &*settings::string("display/window/stretch/scale_mode")? == "integer";
        let mut factor = settings::get("display/window/stretch/scale")?.to_float()? as f32;
        if is_integer {
            factor = factor.floor().max(1.);
        }
        let is_scaled = matches!(&*mode, "canvas_items" | "viewport") && !project.contains(&0.);
        let mut placed = Transform2::IDENTITY;
        // The pixels it has, and the size the project sees instead.
        let (pixels, seen) = if !is_scaled {
            (full, full.map(|v| v / factor))
        } else {
            let (wanted, real) = (project[0] / project[1], full[0] / full[1]);
            let (mut view, mut screen) = (project, full);
            if &*aspect != "ignore" && !is_near(wanted, real) {
                let is_wider = wanted < real;
                let fills = match &*aspect {
                    "expand" => true,
                    "keep_height" => is_wider,
                    "keep_width" => !is_wider,
                    _ => false,
                };
                match (is_wider, fills) {
                    (true, true) => view[0] = project[1] * real,
                    (true, false) => screen[0] = full[1] * wanted,
                    (false, true) => view[1] = project[0] / real,
                    (false, false) => screen[1] = full[0] / wanted,
                }
            }
            screen = floor(screen);
            view = floor(view);
            if is_integer {
                let [x, y] = floor(divided(screen, view));
                let by = x.min(y).max(1.);
                screen = view.map(|v| v * by);
            }
            let margin = std::array::from_fn(|i| match screen[i] < full[i] {
                true => ((f64::from(full[i]) - f64::from(screen[i])) / 2.).round() as f32,
                false => 0.,
            });
            placed = Transform2::new([1.; 2], margin);
            if &*mode == "viewport" {
                let pixels = floor(view.map(|v| v / factor));
                if !pixels.contains(&0.) {
                    placed = placed.times(&Transform2::new(divided(screen, pixels), [0.; 2]));
                }
                (pixels, [0.; 2])
            } else {
                (screen, view.map(|v| v / factor))
            }
        };
        let stretch = match seen[0] > 0. && seen[1] > 0. {
            true => Transform2::new(divided(pixels, seen), [0.; 2]),
            false => Transform2::IDENTITY,
        };
        Ok(Self {
            size,
            transform: placed.times(&stretch),
            stretch,
            visible: match seen {
                [0., 0.] => pixels.map(|v| v.max(2.)),
                seen => seen,
            },
            handled: Cell::new(false),
            disabled: Cell::new(false),
            locally: Cell::new(true),
            shortcut: Cell::new(settings::flag(
                "display/window/size/enable_toggle_fullscreen_shortcut",
            )?),
        })
    }
    pub fn is_handled(&self) -> bool {
        self.handled.get()
    }
    pub fn mouse(&self) -> Result<V2> {
        Ok(self.transform.inverse()?.apply(input::mouse_position()))
    }
    pub fn rect(&self) -> Value {
        let [x, y] = self.visible.map(f64::from);
        math(T::Rect2, [0., 0., x, y])
    }

    pub fn property(&self, name: &str) -> Option<Value> {
        Some(match name {
            "size" => math(T::Vector2i, self.size.map(|v| v as f64)),
            "gui_disable_input" => Value::Bool(self.disabled.get()),
            "handle_input_locally" => Value::Bool(self.locally.get()),
            "fullscreen_shortcut_enabled" => Value::Bool(self.shortcut.get()),
            _ => return None,
        })
    }
    pub fn set_property(&self, name: &str, value: &Value) -> bool {
        let cell = match name {
            "gui_disable_input" => &self.disabled,
            "handle_input_locally" => &self.locally,
            "fullscreen_shortcut_enabled" => &self.shortcut,
            _ => return false,
        };
        cell.set(value.truthy());
        true
    }
    pub fn call(&self, root: &Obj, name: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(Some(match (name, args) {
            ("set_input_as_handled", []) => {
                self.handled.set(true);
                Value::Nil
            }
            ("is_input_handled", []) => Value::Bool(self.handled.get()),
            ("push_input", [event, rest @ ..]) => {
                if !root.is_inside() {
                    failed("!is_inside_tree()", "")?;
                } else if let Some(event) = required(event, "p_event", "") {
                    push(root, event, rest.first().is_some_and(Value::truthy))?;
                }
                Value::Nil
            }
            ("get_mouse_position", []) => space::vector2(self.mouse()?),
            ("get_visible_rect", []) => self.rect(),
            ("get_final_transform" | "get_screen_transform", []) => self.transform.to_value(),
            ("get_stretch_transform", []) => self.stretch.to_value(),
            _ => return Ok(None),
        }))
    }
}

/// `Window::_window_input`: what the system sends to the root window.
pub fn receive(event: &Obj) -> Result<()> {
    let Ok(tree) = vm::tree() else {
        return Ok(());
    };
    let root = &tree.scene_tree().root;
    if !root.is_inside() {
        return Ok(());
    }
    if event.event_int("device")? != INTERNAL {
        root.emit("window_input", vec![Value::Object(event.clone())])?;
    }
    if tree.scene_tree().window.shortcut.get()
        && let Some(found) = input::status(event, "ui_toggle_fullscreen", false)?
        && found.pressed
        && !event.is_event_echo()?
    {
        needs_none("the shortcut for the full screen")?;
    }
    match root.is_inside() {
        true => push(root, event, false),
        false => Ok(()),
    }
}

/// `_propagate_window_notification`, from the root window.
pub fn tell(what: i64) -> Result<()> {
    fn tell(node: &Obj, what: i64) -> Result<()> {
        node.notification(what)?;
        for child in node.children() {
            if !vm::inherits(&child.native, "Window") {
                tell(&child, what)?;
            }
        }
        Ok(())
    }
    tell(&vm::tree()?.scene_tree().root, what)
}

/// `Viewport::push_input`. There is no interface between `_input` and the rest.
fn push(root: &Obj, event: &Obj, is_local: bool) -> Result<()> {
    const INPUT: usize = 0;
    const SHORTCUT: usize = 1;
    const UNHANDLED_KEY: usize = 2;
    const UNHANDLED: usize = 3;
    let tree = vm::tree()?;
    let window = &tree.scene_tree().window;
    if window.disabled.get() {
        return Ok(());
    }
    window.handled.set(false);
    let event = match is_local {
        true => event.clone(),
        false => {
            let local = event.transformed(&window.transform.inverse()?, [0.; 2])?;
            if local.event_kind().is_some_and(Kind::is_mouse)
                && let Some(at) = local.kept_property("position")
            {
                local.keep_property("global_position", at);
            }
            local
        }
    };
    let kind = event.event_kind();
    let is_key = kind == Some(Kind::Key);
    let is_shortcut = matches!(kind, Some(Kind::Key | Kind::Shortcut | Kind::JoypadButton));
    for (group, takes) in [
        (INPUT, true),
        (SHORTCUT, is_shortcut),
        (UNHANDLED_KEY, is_key),
        (UNHANDLED, true),
    ] {
        if group == SHORTCUT
            && kind == Some(Kind::MouseButton)
            && !(window.handled.get() && event.is_event_pressed()?)
        {
            // The interface looks at the button, even without controls.
            input::button_mask(event.event_int("button_index")?);
        }
        if takes && !window.handled.get() {
            if !root.is_inside() {
                return failed("!is_inside_tree()", "");
            }
            tree.scene_tree().send(group, &event)?;
        }
    }
    Ok(())
}

// ---- What nodes ask of it ----

impl Obj {
    /// The methods of every node about the window it is in.
    pub fn call_in_window(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let tree = vm::tree();
        let window = || match (&tree, self.is_inside()) {
            (Ok(tree), true) => Some(tree.scene_tree()),
            _ => None,
        };
        Ok(Some(match (name, args) {
            ("get_viewport" | "get_window", []) => window()
                .map_or(Value::Empty(T::Object), |tree| {
                    Value::Object(tree.root.clone())
                }),
            ("get_viewport_rect", []) if self.is_canvas() => match window() {
                Some(tree) => tree.window.rect(),
                None => refused(
                    math(T::Rect2, [0.; 4]),
                    "Condition \"!is_inside_tree()\" is true. Returning: Rect2()",
                    "",
                )?,
            },
            ("get_global_mouse_position" | "get_local_mouse_position", []) if self.is_canvas() => {
                let Some(tree) = window() else {
                    let code = "Parameter \"get_viewport()\" is null.";
                    return refused(Some(space::vector2([0.; 2])), code, "");
                };
                let at = tree.window.mouse()?;
                space::vector2(match name {
                    "get_local_mouse_position" => self.global2().inverse()?.apply(at),
                    _ => at,
                })
            }
            ("make_input_local", [event]) if self.is_canvas() => {
                let Some(event) = required(event, "p_event", "") else {
                    return Ok(Some(Value::Empty(T::Object)));
                };
                if window().is_none() {
                    return refused(
                        Some(Value::Object(event.clone())),
                        "Condition \"!is_inside_tree()\" is true. Returning: event",
                        "",
                    );
                }
                let local = event.transformed(&self.global2().inverse()?, [0.; 2])?;
                Value::Object(local)
            }
            _ => return Ok(None),
        }))
    }
}
