//! The test of the Script panel, on the platformer's stage: open the root
//! node's script, type a line, check that keys bound to shortcuts type text
//! instead, undo and redo, then save. In the new script of ExtraFloor1, a
//! wrong line gets gdanalyzer's error, then a line is formatted with gdtidy.
//! platformer.sh then checks the files and has Godot parse them.

use crate::Workbench;
use crate::commands::{Command, RunCommand};
use crate::layout::Panel;
use crate::script::diagnostics::Severity;
use gpui::{App, EntityInputHandler, Window, point, px};

/// Delivers printable text through GPUI's simulated text input handler.
pub(super) fn type_text(text: &str, window: &mut Window, cx: &mut App) {
    let mut key = gpui::Keystroke::parse("p").unwrap();
    key.key_char = Some(text.into());
    window.dispatch_keystroke(key, cx);
}

fn measure_component(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    use std::{fmt::Write as _, time::Instant};

    let mut large = String::from("extends Node3D\n");
    for index in 1..4998 {
        if index > 1 {
            large.push('\n');
        }
        write!(large, "var value_{index}: int = {index}").unwrap();
    }
    large.push_str("\nfunc _ready() -> void:\n\tprint()");
    assert_eq!(large.lines().count(), 5000);
    let original = entity.update(cx, |this, _| {
        let open = this.script.open.as_mut().unwrap();
        open.component = None;
        std::mem::replace(&mut open.buffer, crate::script::buffer::Buffer::new(&large))
    }).unwrap();
    window.refresh();
    window.draw(cx).clear(cx);
    let editor = entity.update(cx, |this, _| this.script.open.as_ref().unwrap()
        .component.as_ref().unwrap().state.clone()).unwrap();
    editor.update(cx, |editor, cx| editor.focus(window, cx));
    window.draw(cx).clear(cx);
    editor.update(cx, |editor, cx| {
        editor.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
        assert!(editor.marked_text_range(window, cx).is_some());
        editor.replace_and_mark_text_in_range(None, "にほん", Some(3..3), window, cx);
        editor.replace_text_in_range(None, "日本", window, cx);
        assert!(editor.marked_text_range(window, cx).is_none());
        assert!(editor.value().starts_with("日本"));
    });
    println!("SCRIPT COMPONENT IME HANDLER PASS marked に → にほん → committed 日本");
    let mut scroll = Vec::new();
    let mut typing = Vec::new();
    for index in 0..120 {
        let start = Instant::now();
        editor.update(cx, |editor, cx| editor.set_scroll_y_f64(-f64::from(index * 780), cx));
        window.draw(cx).clear(cx);
        scroll.push(start.elapsed().as_secs_f64() * 1000.);
    }
    assert!(editor.read(cx).scroll_y_f64() < -80_000., "the editor scrolled through the document");
    editor.update(cx, |editor, cx| {
        editor.set_cursor_position(gpui_component::input::Position::new(4999, 7), window, cx);
    });
    window.draw(cx).clear(cx);
    for _ in 0..120 {
        let start = Instant::now();
        type_text("v", window, cx);
        entity.update(cx, |this, cx| this.script_component_changed(cx)).unwrap();
        window.draw(cx).clear(cx);
        typing.push(start.elapsed().as_secs_f64() * 1000.);
    }
    assert_eq!(editor.read(cx).value().lines().last().unwrap(), format!("\tprint({})", "v".repeat(120)));
    for (name, samples) in [("scroll", &mut scroll), ("typing", &mut typing)] {
        samples.sort_by(f64::total_cmp);
        println!("SCRIPT COMPONENT FRAME {name} n={} p50={:.2}ms p95={:.2}ms max={:.2}ms",
            samples.len(), samples[59], samples[113], samples[119]);
    }
    entity.update(cx, |this, _| {
        let open = this.script.open.as_mut().unwrap();
        open.component = None;
        open.buffer = original;
        this.script.completion = None;
    }).unwrap();
    window.refresh();
    window.draw(cx).clear(cx);
}

fn line(entity: &gpui::WeakEntity<Workbench>, cx: &mut App, index: usize) -> String {
    entity.update(cx, |this, cx| {
        this.pull_script_component(cx);
        this.script.open.as_ref().unwrap().buffer.line(index).to_owned()
    }).unwrap()
}

/// The next step, on a selection Godot reports: the first selection, then
/// the reload after the script was attached.
pub(crate) fn next(this: &mut Workbench) -> Option<crate::TestInput> {
    let step = match this.script.test_step {
        0 => 1,
        1 if this.document.node_script("ExtraFloor1").is_some() && !this.busy() => 2,
        _ => return None,
    };
    this.script.test_step = step;
    Some(crate::TestInput::Script(step))
}

/// The analysis of the open script: (line, severity, message), once it is up to date.
fn found(entity: &gpui::WeakEntity<Workbench>, cx: &mut App) -> Vec<(usize, Severity, String)> {
    entity
        .update(cx, |this, _| {
            this.script.open.as_ref().unwrap().diagnostics.iter().map(|d| (d.line, d.severity, d.message.clone())).collect()
        })
        .unwrap()
}

/// Runs `step` once gdanalyzer has looked at the text as it is now.
fn after_analysis(step: u8, entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    entity.update(cx, |this, _| this.script.test_wait = Some(step)).unwrap();
    window.draw(cx).clear(cx);
}

const DELTA: &str = "The parameter \"delta\" is never used in the function \"_process()\"";

pub(crate) fn verify(step: u8, entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let focus = entity.update(cx, |this, _| this.focus.clone()).unwrap();
    match step {
        3 => return verify_new_script(entity, window, cx),
        4 => return verify_error(entity, window, cx),
        5 => return verify_saved(entity, window, cx),
        _ => {}
    }
    if step == 1 {
        // ExtraFloor1 has no script: attach one.
        assert!(!entity.update(cx, |this, _| this.can_open_node_script()).unwrap());
        focus.dispatch_action(&RunCommand(Command::AttachScript), window, cx);
        window.draw(cx).clear(cx);
        entity
            .update(cx, |this, _| {
                let open = this.script.open.as_ref().unwrap_or_else(|| panic!("the new script opens: {} {:?} {:?}", this.status, this.properties.path, this.selected_paths));
                assert_eq!(open.resource, "res://stage/extra_floor_1.gd");
                assert!(open.buffer.text().starts_with("extends MeshInstance3D\n"), "{}", open.buffer.text());
                assert!(open.path.exists() && !open.buffer.dirty());
            })
            .unwrap();
        crate::demo::frame(window, 1200, None);
        return;
    }
    entity
        .update(cx, |this, _| {
            let text = this.document.text();
            assert!(text.contains("path=\"res://stage/extra_floor_1.gd\""), "{text}");
            assert!(this.document.dirty() && this.can_open_node_script());
            println!("SCRIPT ATTACH PASS");
            this.set_selection(vec![".".into()], None);
        })
        .unwrap();
    focus.dispatch_action(&RunCommand(Command::OpenScript), window, cx);
    window.draw(cx).clear(cx);
    let original = entity
        .update(cx, |this, _| {
            let open = this.script.open.as_ref().expect("the stage's script opens");
            assert_eq!(open.resource, "res://stage/stage.gd");
            assert!(this.panel_shown(Panel::Script) && !this.panel_shown(Panel::Viewport), "a tab in place of the 3D view");
            assert!(this.layout.dock.as_ref().unwrap().contains(Panel::Viewport));
            std::fs::read_to_string(&open.path).unwrap()
        })
        .unwrap();
    assert_eq!(line(entity, cx, 3), "func _ready() -> void:");
    println!("SCRIPT OPEN PASS");
    if std::env::var_os("WORKBENCH_SCRIPT_MEASURE").is_some() {
        measure_component(entity, window, cx);
    }

    // A click past the end of line 4 puts the cursor there.
    let target = entity
        .update(cx, |this, _| this.script.origin + point(px(260.), px(crate::script::LINE * 3.5)))
        .unwrap();
    crate::run_test_input(crate::TestInput::Click(target), window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, cx| {
            this.pull_script_component(cx);
            assert!(this.script.editing && this.typing());
            assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor, crate::script::buffer::Pos::new(3, 22));
        })
        .unwrap();
    // Switching to another application blurs the editor but leaves it the focus:
    // back in the window, Godot's tool keys must still type.
    let editor = entity
        .update(cx, |this, _| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone())
        .unwrap();
    // Events reach the Workbench after the test step: call its handler.
    entity.update(cx, |this, cx| this.script_component_blurred(window, cx)).unwrap();
    assert!(entity.update(cx, |this, _| this.script.editing && this.typing()).unwrap(), "a blur that keeps the focus");
    // Focus given while the window was inactive emits no focus event: the editor still types.
    entity.update(cx, |this, _| this.script.editing = false).unwrap();
    window.draw(cx).clear(cx);
    assert!(entity.update(cx, |this, _| this.script.editing).unwrap(), "the focused editor types");
    // A blur during a composition: the editor keeps the text, so the input method
    // must drop its copy, or it types it again when the input source changes.
    let marked = |cx: &mut App| {
        entity.update(cx, |this, _| this.script.open.as_ref().unwrap().component.as_ref().unwrap().marked).unwrap()
    };
    editor.update(cx, |editor, cx| editor.replace_and_mark_text_in_range(None, "に", None, window, cx));
    window.draw(cx).clear(cx);
    assert!(marked(cx), "a composition is tracked");
    entity.update(cx, |this, cx| this.script_component_blurred(window, cx)).unwrap();
    assert!(!marked(cx), "the input method was told to drop it");
    editor.update(cx, |editor, cx| {
        editor.replace_and_mark_text_in_range(None, "", None, window, cx);
        editor.unmark_text(window, cx);
    });
    window.draw(cx).clear(cx);
    crate::verify::input::test_code_key("enter", window, cx);
    window.draw(cx).clear(cx);
    type_text("print(\"GDSuite Workbench\")", window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 600, None);
    assert_eq!(line(entity, cx, 4), "\tprint(\"GDSuite Workbench\")", "Enter indents after a colon");
    println!("SCRIPT EDIT PASS");

    // W picks the move tool and Backspace deletes nodes with Godot's keys: here they type.
    let (nodes, scene) = entity.update(cx, |this, _| (this.nodes.len(), this.document.text().to_owned())).unwrap();
    // A cursor move ends the native editor's typing group before the next word.
    crate::verify::input::test_code_key("left", window, cx);
    crate::verify::input::test_code_key("right", window, cx);
    window.dispatch_keystroke(gpui::Keystroke::parse("w").unwrap(), cx);
    assert_eq!(line(entity, cx, 4), "\tprint(\"GDSuite Workbench\")w");
    crate::verify::input::test_code_key("backspace", window, cx);
    crate::verify::input::test_code_key("cmd-z", window, cx);
    entity
        .update(cx, |this, _| {
            assert_eq!(this.nodes.len(), nodes, "no node was deleted");
            assert_eq!(this.document.text(), scene, "the scene did not change");
        })
        .unwrap();
    assert_eq!(line(entity, cx, 4), "\tprint(\"GDSuite Workbench\")w", "⌘Z undoes the script's last edit");
    println!("SCRIPT KEYS PASS");

    crate::verify::input::test_code_key("cmd-z", window, cx);
    crate::verify::input::test_code_key("cmd-z", window, cx);
    assert_eq!(line(entity, cx, 4), "\t");
    crate::verify::input::test_code_key("cmd-shift-z", window, cx);
    assert_eq!(line(entity, cx, 4), "\tprint(\"GDSuite Workbench\")");
    println!("SCRIPT UNDO PASS");

    crate::verify::input::test_code_key("cmd-s", window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    entity
        .update(cx, |this, _| {
            let open = this.script.open.as_ref().unwrap();
            assert!(!open.buffer.dirty(), "{}", this.status);
            let saved = std::fs::read_to_string(&open.path).unwrap();
            let expected = original.replacen("-> void:\n", "-> void:\n\tprint(\"GDSuite Workbench\")\n", 1);
            assert_eq!(saved, expected);
        })
        .unwrap();
    println!("SCRIPT SAVE PASS");
    // Enregistrer la scène saves the scene and the open script, even from the editor.
    focus.dispatch_action(&RunCommand(Command::Save), window, cx);
    entity.update(cx, |this, _| assert!(!this.document.dirty(), "{}", this.status)).unwrap();

    // Then ExtraFloor1's new script, from the project's files.
    entity
        .update(cx, |this, cx| {
            let file = this.files.root().join("stage/extra_floor_1.gd");
            this.open_script(&file, cx);
        })
        .unwrap();
    after_analysis(3, entity, window, cx);
}

/// Godot's template has one warning, as in Godot: `delta` is not used.
fn verify_new_script(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let found = found(entity, cx);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].1), (9, Severity::Warning));
    assert!(found[0].2.starts_with(DELTA), "{found:?}");
    // A wrong line under `extends`, typed at the end of the first line.
    let target = entity.update(cx, |this, _| this.script.origin + point(px(260.), px(crate::script::LINE * 0.5))).unwrap();
    crate::run_test_input(crate::TestInput::Click(target), window, cx);
    crate::verify::input::test_code_key("enter", window, cx);
    type_text("var speed: int = \"fast\"", window, cx);
    assert_eq!(line(entity, cx, 1), "var speed: int = \"fast\"");
    after_analysis(4, entity, window, cx);
}

fn verify_error(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let found = found(entity, cx);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], (1, Severity::Error, "Cannot assign a value of type \"String\" as \"int\".".to_string()));
    assert_eq!((found[1].0, found[1].1), (10, Severity::Warning), "the warning follows its line");
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1500, None);
    println!("SCRIPT DIAGNOSTICS PASS");

    // The line replaced by one gdtidy formats, with ⌥⇧F.
    crate::verify::input::test_code_key(if crate::keys::MAC { "cmd-shift-left" } else { "shift-home" }, window, cx);
    type_text("var count=1", window, cx);
    assert_eq!(line(entity, cx, 1), "var count=1");
    crate::verify::input::test_code_key("alt-shift-f", window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    assert_eq!(line(entity, cx, 1), "var count = 1", "{}", entity.update(cx, |this, _| this.status.clone()).unwrap());
    crate::verify::input::test_code_key("cmd-z", window, cx);
    assert_eq!(line(entity, cx, 1), "var count=1", "one undo step");
    crate::verify::input::test_code_key("cmd-shift-z", window, cx);
    assert_eq!(line(entity, cx, 1), "var count = 1");
    println!("SCRIPT FORMAT PASS");

    // Saving analyzes the text and writes what was found in Sortie, as Godot does.
    crate::verify::input::test_code_key("cmd-s", window, cx);
    after_analysis(5, entity, window, cx);
}

fn verify_saved(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let focus = entity.update(cx, |this, _| this.focus.clone()).unwrap();
    entity
        .update(cx, |this, _| {
            let open = this.script.open.as_ref().unwrap();
            assert!(!open.buffer.dirty(), "{}", this.status);
            // The platformer turns on Godot's warning for untyped declarations.
            let found: Vec<_> = open.diagnostics.iter().map(|d| (d.line, d.severity, d.message.clone())).collect();
            assert_eq!(found.len(), 2, "{found:?}");
            assert_eq!(found[0], (1, Severity::Warning, "Variable \"count\" has no static type. (UNTYPED_DECLARATION)".to_string()));
            assert!(this.output.stream.contains("WARNING: res://stage/extra_floor_1.gd:2 - Variable \"count\" has no static type."));
            assert!(this.output.stream.contains(&format!("WARNING: res://stage/extra_floor_1.gd:11 - {DELTA}")));
        })
        .unwrap();
    println!("SCRIPT OUTPUT PASS");
    verify_find(entity, window, cx);
    verify_definition(entity, window, cx);
    verify_completion(entity, window, cx);
    focus.dispatch_action(&RunCommand(Command::Quit), window, cx);
}

/// Go to line, then find and replace `pass` with `return`, as in Godot.
fn verify_find(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    use crate::script::buffer::Pos;
    let selection = |entity: &gpui::WeakEntity<Workbench>, cx: &mut App| {
        entity.update(cx, |this, _| this.script.open.as_ref().unwrap().buffer.selection()).unwrap()
    };
    let result = |line: usize| Some((Pos::new(line, 1), Pos::new(line, 5)));
    crate::verify::input::test_code_key("cmd-l", window, cx);
    type_text("6", window, cx);
    crate::verify::input::test_code_key("enter", window, cx);
    entity
        .update(cx, |this, _| {
            assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor, Pos::new(5, 0), "⌘L 6 goes to line 6");
            assert!(this.script.editing && this.script.prompt.is_none());
        })
        .unwrap();
    println!("SCRIPT GOTO PASS");

    crate::verify::input::test_code_key("cmd-f", window, cx);
    type_text("pass", window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    assert_eq!(selection(entity, cx), result(6), "typing finds the first result after the cursor");
    assert_eq!(entity.update(cx, |this, _| this.find_count()).unwrap(), (Some(1), 2));
    let shown = entity
        .update(cx, |this, _| this.script.open.as_ref().unwrap().component.as_ref().unwrap().shown_results.len())
        .unwrap();
    assert_eq!(shown, 2, "the editor frames both results");
    crate::verify::input::test_code_key("enter", window, cx);
    assert_eq!(selection(entity, cx), result(11));
    crate::verify::input::test_code_key("enter", window, cx);
    assert_eq!(selection(entity, cx), result(6), "Enter goes around to the first one");
    crate::verify::input::test_code_key("shift-enter", window, cx);
    assert_eq!(selection(entity, cx), result(11), "⇧Entrée goes back, around the start");
    crate::verify::input::test_code_key("cmd-g", window, cx);
    assert_eq!(selection(entity, cx), result(6), "⌘G finds the next one");

    // ⌥⌘F shows the replace field: Enter replaces the selected result, ⌘Entrée every other one.
    crate::verify::input::test_code_key("cmd-alt-f", window, cx);
    type_text("return", window, cx);
    crate::verify::input::test_code_key("enter", window, cx);
    assert_eq!(line(entity, cx, 6), "\treturn # Replace with function body.");
    assert_eq!(selection(entity, cx), result(11), "then the next result is selected");
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    crate::verify::input::test_code_key("cmd-enter", window, cx);
    assert_eq!(line(entity, cx, 11), "\treturn");
    assert_eq!(entity.update(cx, |this, _| this.find_count()).unwrap(), (None, 0));
    crate::verify::input::test_code_key("cmd-z", window, cx);
    assert_eq!(line(entity, cx, 11), "\tpass", "⌘Z undoes Tout remplacer at once");
    crate::verify::input::test_code_key("cmd-shift-z", window, cx);
    crate::verify::input::test_code_key("escape", window, cx);
    entity.update(cx, |this, _| assert!(this.script.editing && this.script.prompt.is_none())).unwrap();
    crate::verify::input::test_code_key("cmd-z", window, cx);
    crate::verify::input::test_code_key("cmd-z", window, cx);
    assert_eq!((line(entity, cx, 6).as_str(), line(entity, cx, 11).as_str()), ("\tpass # Replace with function body.", "\tpass"));
    crate::verify::input::test_code_key("cmd-shift-z", window, cx);
    crate::verify::input::test_code_key("cmd-shift-z", window, cx);
    assert_eq!(line(entity, cx, 11), "\treturn");
    crate::verify::input::test_code_key("cmd-s", window, cx);
    entity.update(cx, |this, _| assert!(!this.script.open.as_ref().unwrap().buffer.dirty())).unwrap();
    println!("SCRIPT FIND PASS");
}

/// A click with ⌘ held.
fn cmd_click(position: gpui::Point<gpui::Pixels>, window: &mut Window, cx: &mut App) {
    let modifiers = crate::keys::COMMAND;
    let button = gpui::MouseButton::Left;
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent { button, position, modifiers, click_count: 1, ..Default::default() }),
        cx,
    );
    window.dispatch_event(
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { button, position, modifiers, click_count: 1 }),
        cx,
    );
}

/// Go to function, then Go to definition: a local with ⌘-click, a class of
/// another script from the menu, and back with ⌃⌘←.
fn verify_definition(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    use crate::script::buffer::Pos;
    let focus = entity.update(cx, |this, _| this.focus.clone()).unwrap();
    let place = |entity: &gpui::WeakEntity<Workbench>, cx: &mut App| {
        entity
            .update(cx, |this, _| {
                let open = this.script.open.as_ref().unwrap();
                (open.resource.clone(), open.buffer.cursor)
            })
            .unwrap()
    };
    let start = place(entity, cx);
    crate::verify::input::test_code_key("ctrl-cmd-j", window, cx);
    type_text("proc", window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    crate::verify::input::test_code_key("enter", window, cx);
    assert_eq!(place(entity, cx).1, Pos::new(10, 5), "⌃⌘J proc goes to _process");
    crate::verify::input::test_code_key("ctrl-cmd-left", window, cx);
    assert_eq!(place(entity, cx), start, "⌃⌘← goes back");
    println!("SCRIPT FUNCTION PASS");

    // ⌘-click on a use of a local variable of the stage's script.
    entity
        .update(cx, |this, cx| {
            let file = this.files.root().join("stage/stage.gd");
            this.open_script(&file, cx);
        })
        .unwrap();
    window.draw(cx).clear(cx);
    assert_eq!(line(entity, cx, 12), "\t\tnew_light.light_energy = 0.25");
    let target = entity
        .update(cx, |this, cx| {
            let open = this.script.open.as_ref().unwrap();
            if let Some(component) = &open.component {
                let text = open.buffer.text_lf();
                let offset = text.find("new_light.light_energy").unwrap() + 2;
                let bounds = component.state.read(cx).range_to_bounds(&(offset..offset + 1))
                    .expect("the local use is visible");
                bounds.center()
            } else {
                this.script.origin + point(crate::script::char_width(window) * 9.5, px(crate::script::LINE * 12.5))
            }
        })
        .unwrap();
    cmd_click(target, window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    let status = entity.update(cx, |this, _| this.status.clone()).unwrap();
    assert_eq!(place(entity, cx), ("res://stage/stage.gd".to_string(), Pos::new(11, 6)), "the declaration of new_light: {status}");
    println!("SCRIPT DEFINITION PASS");

    // A class_name of another script, from the menu.
    entity
        .update(cx, |this, cx| {
            let file = this.files.root().join("enemy/enemy.gd");
            this.open_script(&file, cx);
            let open = this.script.open.as_mut().unwrap();
            let col = open.buffer.line(34).find("Bullet").expect("enemy.gd tests for a Bullet") + 2;
            open.buffer.set_cursor(Pos::new(34, col), false);
        })
        .unwrap();
    let on_bullet = place(entity, cx);
    focus.dispatch_action(&RunCommand(Command::GotoDefinition), window, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    let status = entity.update(cx, |this, _| this.status.clone()).unwrap();
    assert_eq!(place(entity, cx), ("res://player/bullet/bullet.gd".to_string(), Pos::new(0, 11)), "{status}");
    focus.dispatch_action(&RunCommand(Command::GoBack), window, cx);
    assert_eq!(place(entity, cx), on_bullet);
    // A name of the engine has no declaration in the project.
    entity
        .update(cx, |this, _| {
            let open = this.script.open.as_mut().unwrap();
            let col = open.buffer.line(33).find("is_instance_valid").unwrap();
            open.buffer.set_cursor(Pos::new(33, col), false);
        })
        .unwrap();
    focus.dispatch_action(&RunCommand(Command::GotoDefinition), window, cx);
    entity
        .update(cx, |this, _| {
            assert_eq!(this.status, "« is_instance_valid » n’a pas de définition dans le projet.");
            assert_eq!(this.script.open.as_ref().unwrap().resource, "res://enemy/enemy.gd");
        })
        .unwrap();
    println!("SCRIPT DEFINITION FILES PASS");
}

/// Completion in enemy.gd: a local as it is typed, then a method of its
/// type after the dot. Everything is undone: the file stays as it was.
fn verify_completion(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    use crate::script::buffer::Pos;
    use crate::script::complete::ItemKind;
    let first = |entity: &gpui::WeakEntity<Workbench>, cx: &mut App| {
        entity
            .update(cx, |this, cx| {
                this.script_component_changed(cx);
                this.finish_completion();
                this.script.completion.as_ref().map(|c| (c.items[c.selected].name.clone(), c.items[c.selected].kind))
            })
            .unwrap()
    };
    entity
        .update(cx, |this, cx| {
            let open = this.script.open.as_mut().unwrap();
            assert_eq!(open.resource, "res://enemy/enemy.gd");
            let end = open.buffer.line(31).len();
            assert!(open.buffer.line(31).starts_with("\t\tvar contact_normal := "));
            open.buffer.set_cursor(Pos::new(31, end), false);
            this.script.editing = true;
            cx.notify();
        })
        .unwrap();
    window.draw(cx).clear(cx);
    crate::verify::input::test_code_key("enter", window, cx);
    type_text("contact_n", window, cx);
    let local = first(entity, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    let at = entity.update(cx, |this, _| {
        let open = this.script.open.as_ref().unwrap();
        (open.buffer.cursor, open.buffer.line(32).to_owned(), this.script.editing)
    }).unwrap();
    assert_eq!(local, Some(("contact_normal".to_string(), ItemKind::Local)), "the local as it is typed at {at:?}");
    crate::verify::input::test_code_key("enter", window, cx);
    assert_eq!(line(entity, cx, 32), "\t\tcontact_normal");
    assert_eq!(first(entity, cx), None, "Enter takes the name and closes the list");
    type_text(".", window, cx);
    type_text("norm", window, cx);
    let method = first(entity, cx);
    window.draw(cx).clear(cx);
    crate::demo::frame(window, 1200, None);
    assert_eq!(method, Some(("normalized".to_string(), ItemKind::Method)), "a method of Vector3");
    crate::verify::input::test_code_key("tab", window, cx);
    assert_eq!(line(entity, cx, 32), "\t\tcontact_normal.normalized()");
    entity.update(cx, |this, _| assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor, Pos::new(32, 29))).unwrap();
    crate::verify::input::test_code_key("ctrl-space", window, cx);
    assert!(first(entity, cx).is_some(), "⌃Espace asks for the list");
    crate::verify::input::test_code_key("escape", window, cx);
    assert_eq!(first(entity, cx), None);
    for _ in 0..30 {
        if !entity.update(cx, |this, cx| {
            this.pull_script_component(cx);
            this.script_dirty()
        }).unwrap() {
            break;
        }
        crate::verify::input::test_code_key("cmd-z", window, cx);
    }
    entity.update(cx, |this, _| assert!(!this.script_dirty(), "undone to the saved text")).unwrap();
    assert_eq!(line(entity, cx, 32), "");
    println!("SCRIPT COMPLETION PASS");
}
