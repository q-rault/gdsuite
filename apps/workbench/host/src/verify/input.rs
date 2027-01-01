//! The clicks, keys and drags that the tests send to the window.

use crate::*;

pub(crate) enum TestInput {
    Click(Point<Pixels>),
    ShiftClick(Point<Pixels>),
    Escape,
    Shortcut(&'static str),
    /// A command chosen in the menu bar.
    Menu(commands::Command),
    /// Right-clicks the test row in the tree and chooses this entry of its menu.
    TreeMenu(&'static str),
    /// A step of the G, R and S test.
    Modal(usize),
    /// Chooses each profile and checks the window's colors.
    Profiles,
    Import,
    Model,
    Debugger,
    Export,
    Crash,
    External,
    Late,
    Scripts,
    Script(u8),
    Signals,
    Launch,
    Canvas,
    Shader,
    Previews,
    Materials,
    NewResource,
    Sliders,
    Cells,
    TileSet,
    Tree,
    Resize,
    Particles,
    CellsEdit,
    /// The SpriteFrames panel, or the regions of textures.
    Sprites(bool),
    Compare,
    Daily,
    Classes,
    Batch,
    Interface,
    Grid,
    Magnet,
    Perspective,
    Layers,
    Groups,
    Handles,
    Comfort,
    Daylight,
    CanvasEdit,
    Follow,
    FilePlaces,
    Presets,
    Docking,
    NewScene,
    Placing,
    ScriptEditor,
    ShaderEditor,
    Audio,
    Calls,
    Project,
    Files,
    RenameFixture,
    ChooseCube,
    SceneRow,
    ReparentRows,
    VisibilityClick,
    BoxPreview {
        start: Point<Pixels>,
        end: Point<Pixels>,
    },
    Release(Point<Pixels>),
    InspectorClick(Component),
    Optic(Property, Option<&'static str>),
    CameraViewClick,
    AnimationStart,
    AnimationButtons(&'static [&'static str]),
    Keys(&'static str),
    Properties(&'static str),
    Tabs(&'static str),
    Level(&'static str),
    Editable(&'static str),
    Views(&'static str),
    LayoutInspectorClick(Component),
    GlobalAxesClick,
    Drag {
        start: Point<Pixels>,
        end: Point<Pixels>,
        cancel: bool,
        snap: bool,
    },
}

/// Runs one test gesture. Demo recordings show the cursor before and after it.
pub(crate) fn run_test_input(input: TestInput, window: &mut Window, cx: &mut App) {
    let (from, to) = match &input {
        TestInput::Click(point) | TestInput::ShiftClick(point) | TestInput::Release(point) => {
            (Some(*point), Some(*point))
        }
        TestInput::BoxPreview { start, end } | TestInput::Drag { start, end, .. } => {
            (Some(*start), Some(*end))
        }
        _ => (None, None),
    };
    if demo::recording() {
        window.draw(cx).clear(cx);
        demo::frame(window, if from.is_some() { 450 } else { 250 }, from);
    }
    run_test_gesture(input, window, cx);
    if demo::recording() {
        window.draw(cx).clear(cx);
        demo::frame(window, 650, to);
    }
}

pub(crate) fn run_test_gesture(input: TestInput, window: &mut Window, cx: &mut App) {
    let (start, end, cancel, snap, release) = match input {
        TestInput::Click(point) => (point, None, false, false, true),
        TestInput::ShiftClick(point) => (point, None, false, true, true),
        TestInput::BoxPreview { start, end } => (start, Some(end), false, false, false),
        TestInput::Release(point) => {
            test_mouse_up(point, gpui::Modifiers::default(), window, cx);
            return;
        }
        TestInput::Escape => {
            test_key("escape", window, cx);
            return;
        }
        TestInput::RenameFixture => {
            // F3 opens the command search, which finds and runs Renommer.
            test_key("f3", window, cx);
            test_text("renommer", window, cx);
            if demo::recording() {
                window.draw(cx).clear(cx);
                demo::frame(window, 1500, None);
            }
            test_key("enter", window, cx);
            // Delete clears the field instead of deleting the node.
            test_key("backspace", window, cx);
            test_text("Plancher Nord", window, cx);
            test_key("enter", window, cx);
            return;
        }
        TestInput::Shortcut(key) => {
            test_key(key, window, cx);
            return;
        }
        TestInput::Menu(command) => {
            window.dispatch_action(Box::new(commands::RunCommand(command)), cx);
            return;
        }
        TestInput::SceneRow
        | TestInput::TreeMenu(_)
        | TestInput::Modal(_)
        | TestInput::Files
        | TestInput::Profiles
        | TestInput::Import
        | TestInput::Model
        | TestInput::Debugger
        | TestInput::Export
        | TestInput::Crash
        | TestInput::External
        | TestInput::Late
        | TestInput::Scripts
        | TestInput::Script(_)
        | TestInput::Signals
        | TestInput::Launch
        | TestInput::Canvas
        | TestInput::Shader
        | TestInput::Previews
        | TestInput::Materials | TestInput::NewResource
        | TestInput::Sliders
        | TestInput::Cells
        | TestInput::TileSet
        | TestInput::Tree
        | TestInput::Resize
        | TestInput::Particles
        | TestInput::CellsEdit
        | TestInput::Sprites(_)
        | TestInput::Compare
        | TestInput::Daily
        | TestInput::Classes
        | TestInput::Batch
        | TestInput::Interface
        | TestInput::Grid
        | TestInput::Magnet
        | TestInput::Perspective
        | TestInput::Layers
        | TestInput::Groups
        | TestInput::Handles
        | TestInput::Comfort
        | TestInput::Daylight
        | TestInput::CanvasEdit
        | TestInput::Follow
        | TestInput::FilePlaces
        | TestInput::Presets
        | TestInput::Docking
        | TestInput::NewScene
        | TestInput::Placing
        | TestInput::ScriptEditor
        | TestInput::ShaderEditor
        | TestInput::Audio
        | TestInput::Calls
        | TestInput::Project
        | TestInput::ReparentRows
        | TestInput::Optic(_, _)
        | TestInput::CameraViewClick
        | TestInput::AnimationStart
        | TestInput::AnimationButtons(_)
        | TestInput::Keys(_)
        | TestInput::Properties(_)
        | TestInput::Tabs(_)
        | TestInput::Level(_)
        | TestInput::Editable(_)
        | TestInput::Views(_)
        | TestInput::VisibilityClick
        | TestInput::InspectorClick(_)
        | TestInput::LayoutInspectorClick(_)
        | TestInput::GlobalAxesClick
        | TestInput::ChooseCube => {
            unreachable!("button hit area must be resolved first")
        }
        TestInput::Drag {
            start,
            end,
            cancel,
            snap,
        } => (start, Some(end), cancel, snap, true),
    };
    let modifiers = gpui::Modifiers {
        shift: snap,
        ..Default::default()
    };
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: start,
            modifiers,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    if let Some(position) = end {
        window.dispatch_event(
            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers,
            }),
            cx,
        );
    }
    if cancel {
        test_key("escape", window, cx);
    }
    if release {
        test_mouse_up(end.unwrap_or(start), modifiers, window, cx);
    }
}

pub(crate) fn test_mouse_up(
    position: Point<Pixels>,
    modifiers: gpui::Modifiers,
    window: &mut Window,
    cx: &mut App,
) {
    window.dispatch_event(
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers,
            click_count: 1,
        }),
        cx,
    );
}

pub(crate) fn test_text(text: &str, window: &mut Window, cx: &mut App) {
    let mut keystroke = gpui::Keystroke::parse("p").unwrap();
    keystroke.key_char = Some(text.into());
    window.dispatch_event(
        gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
}

/// Presses a shortcut of macOS, as this system has it.
pub(crate) fn test_key(key: &str, window: &mut Window, cx: &mut App) {
    press_key(&crate::keys::local(key), window, cx);
}

/// The same while a code editor has the keys.
pub(crate) fn test_code_key(key: &str, window: &mut Window, cx: &mut App) {
    press_key(&crate::keys::code(key), window, cx);
}

fn press_key(key: &str, window: &mut Window, cx: &mut App) {
    window.dispatch_event(
        gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse_with_os(key, cx.platform_info().os).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
}

pub(crate) fn verify_panel_editing(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let (expand, original) = entity
        .update(cx, |this, _| {
            (
                this.workspace_controls.verify_expand.unwrap(),
                this.layout.dock.clone(),
            )
        })
        .unwrap();
    run_test_input(TestInput::Click(expand), window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| {
            assert!(this.panel_shown(Panel::Inspector));
            assert!(!this.panel_shown(Panel::Viewport));
            assert_eq!(this.layout.dock, original);
            assert!(this.inspector_pane.size.width > px(790.));
        })
        .unwrap();

    test_key("escape", window, cx);
    window.draw(cx).clear(cx);
    let source = entity
        .update(cx, |this, _| {
            assert!(this.panel_shown(Panel::Viewport));
            this.workspace_controls.verify_grip.unwrap()
        })
        .unwrap();
    let modifiers = gpui::Modifiers::default();
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: source,
            modifiers,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    let move_pointer = |position, window: &mut Window, cx: &mut App| {
        window.dispatch_event(
            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers,
            }),
            cx,
        );
    };
    move_pointer(source + gpui::point(px(-12.), px(4.)), window, cx);
    window.draw(cx).clear(cx);
    let target = entity
        .update(cx, |this, _| {
            let areas = this.workspace_controls.areas.borrow();
            areas.iter().find(|(panel, _)| *panel == Panel::Scene).expect("the tree has an area").1.center()
        })
        .unwrap();
    move_pointer(target, window, cx);
    window.draw(cx).clear(cx);
    // The middle of the tree would take it as a tab, and says so.
    entity.update(cx, |this, _| assert!(this.workspace_controls.floats())).unwrap();
    test_mouse_up(target, modifiers, window, cx);
    window.draw(cx).clear(cx);
    let stock = entity
        .update(cx, |this, _| {
            let dock = this.layout.dock.as_ref().unwrap();
            assert!(dock.contains(Panel::Scene) && !dock.shows(Panel::Scene));
            assert!(dock.shows(Panel::Inspector) && dock.shows(Panel::Viewport));
            assert_eq!(this.selected_paths.as_slice(), ["ExtraFloor1"]);
            assert!(this.document.dirty() && this.document.can_undo());
            this.workspace_controls.verify_grip.unwrap()
        })
        .unwrap();
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: stock,
            modifiers,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    move_pointer(stock + gpui::point(px(-12.), px(4.)), window, cx);
    window.draw(cx).clear(cx);
    let edge = entity
        .update(cx, |this, _| {
            let body = this.workspace_controls.body.get();
            gpui::point(body.center().x, body.bottom() - px(8.))
        })
        .unwrap();
    move_pointer(edge, window, cx);
    test_mouse_up(edge, modifiers, window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, cx| {
            assert!(!this.workspace_controls.floats());
            assert!(matches!(
                this.layout.dock.as_ref(),
                Some(layout::Dock::Split { axis: layout::Axis::Vertical, second, .. })
                    if second.shows(Panel::Inspector)
            ));
            this.reset_layout(cx);
        })
        .unwrap();
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| assert_eq!(this.layout.dock, original))
        .unwrap();
    println!("PANEL EDITING PASS inspector expanded, restored, docked as a tab, then along the bottom edge");
}
