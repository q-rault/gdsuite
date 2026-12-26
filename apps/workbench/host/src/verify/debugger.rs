//! The `debugger` mode, with real clicks and keys: a breakpoint beside a line,
//! F5, steps in and out of a function, variables, an expression,
//! the nodes of the running game, the profiler, a pause, a script changed
//! while the game runs, then an error of the game.

use super::materials::Test;
use crate::commands::Command;
use crate::layout::Panel;
use crate::script::buffer::Pos;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, WeakEntity, Window};
use gpui_component::input::{GutterColumn, InputHitArea};
use std::time::{Duration, Instant};

const SCRIPT: &str = "res://debugger/player.gd";
/// Lines of the script, from 0.
const CALL: usize = 8;
const SUM: usize = 13;
const TICK: usize = 22;

impl Test<'_> {
    fn draw(&mut self) {
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
    }

    /// Clicks beside the number of a line, where its breakpoint goes.
    fn click_gutter(&mut self, line: usize) {
        self.with(|this| this.place_cursor(Pos::new(line, 0)));
        self.draw();
        let state = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
        let state = state.read(self.cx);
        let row = state.row_bounds(line).expect("the line is in view");
        let at = (0..400)
            .map(|x| gpui::point(gpui::px(x as f32 * 2.), row.center().y))
            .find(|at| {
                let hit = state.hit_test(*at);
                hit.is_some_and(|hit| hit.row == Some(line) && matches!(hit.area, InputHitArea::Gutter { column: Some(GutterColumn::Icons), .. }))
            })
            .expect("a column for the breakpoints");
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn stopped_at(&mut self, function: &str, line: usize) -> bool {
        self.with(|this| this.debugger.stopped_in(function, line + 1))
    }

    fn row(&mut self, path: &str) -> Option<String> {
        self.with(|this| this.debugger.shown(path))
    }

    fn type_in(&mut self, text: &str) {
        crate::test_text(text, self.window, self.cx);
        self.draw();
        test_key("enter", self.window, self.cx);
        self.with(|this| assert!(this.number_input.is_none(), "{text}: {}", this.status));
    }

    /// Types a property of the chosen node of the running game.
    fn change_in_game(&mut self, key: &str, text: &str) {
        self.with(|this| this.debugger.scroll_to(&format!("node/{key}")));
        self.hit(&format!("debug:row:node/{key}"));
        self.with(|this| assert!(this.number_input.is_some(), "{key} does not open"));
        self.type_in(text);
    }

    /// Runs one step. False when it has to wait.
    fn debugger_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                let path = self.with(|this| this.files.root().join("debugger/player.gd"));
                self.entity.update(self.cx, |this, cx| this.open_script(&path, cx)).unwrap();
            }
            1 => {
                self.click_gutter(CALL);
                self.with(|this| {
                    assert_eq!(this.script_marks(), (vec![CALL], None), "{}", this.status);
                    assert!(!this.debugger.can_run(Command::DebugStepOver));
                });
                test_key("f5", self.window, self.cx);
            }
            2 => {
                if !self.stopped_at("_ready", CALL) || self.row("0/start").is_none() || self.row("1/health").is_none() {
                    return false;
                }
                self.with(|this| {
                    assert!(this.panel_shown(Panel::Debugger) && this.panel_shown(Panel::Script));
                    assert_eq!(this.script_marks(), (vec![CALL], Some(CALL)), "the line is shown in the script");
                    assert!(!this.output.stream.contains("DEBUGGER TOTAL"), "the game waits");
                });
                assert_eq!(self.row("0/start").as_deref(), Some("(1.0, 2.0)"));
                assert_eq!(self.row("1/health").as_deref(), Some("3"));
                println!("DEBUGGER STOP PASS a click beside a line, F5, and the game stops there with its variables");
                self.hit("debug:expression");
                self.type_in("health * 10 + start.x");
            }
            3 => {
                // The name of the row is the expression itself.
                if self.row("3/health * 10 + start.x").as_deref() != Some("31.0") {
                    return false;
                }
                self.hit("debug:expression");
                self.type_in("Engine.get_version_info().major");
            }
            4 => {
                if self.row("3/Engine.get_version_info().major").as_deref() != Some("4") {
                    return false;
                }
                println!("DEBUGGER EXPRESSION PASS a member, a local and a singleton evaluated where the game stopped");
                test_key("f11", self.window, self.cx);
            }
            5 => {
                if !self.stopped_at("add", SUM) || self.row("0/b").is_none() {
                    return false;
                }
                assert_eq!((self.row("0/a").as_deref(), self.row("0/b").as_deref()), (Some("3"), Some("4")));
                self.hit("debug:frame:1");
            }
            6 => {
                // The caller, chosen in the stack.
                if self.row("0/start").is_none() {
                    return false;
                }
                self.with(|this| assert_eq!(this.script_marks().1, Some(CALL)));
                test_key("alt-f11", self.window, self.cx);
            }
            7 => {
                if !self.stopped_at("_ready", CALL + 1) && !self.stopped_at("_ready", CALL) {
                    return false;
                }
                self.hit("debug:DebugStepOver");
            }
            8 => {
                if self.with(|this| !this.output.stream.contains("DEBUGGER TOTAL 7 (1.0, 2.0)")) {
                    if self.stopped_at("_ready", CALL + 1) && self.row("0/total").as_deref() == Some("7") {
                        self.hit("debug:DebugStepOver");
                    }
                    return false;
                }
                println!("DEBUGGER STEPS PASS into the function, its caller, out and over");
            }
            9 => {
                if !self.with(|this| this.debugger.stopped()) || self.row("1/self").is_none() {
                    return false;
                }
                // The variables of the function may push it out of the list.
                self.with(|this| this.debugger.scroll_to("1/bag"));
                self.hit("debug:row:1/bag");
                assert_eq!(self.row("1/bag/0").as_deref(), Some("2"));
                self.with(|this| this.debugger.scroll_to("1/self"));
                self.hit("debug:row:1/self");
            }
            10 => {
                if self.row("1/self/position").is_none() {
                    return false;
                }
                assert_eq!(self.row("1/self/health").as_deref(), Some("3"));
                assert_eq!(self.row("1/self/position").as_deref(), Some("(0.0, 0.0, 0.0)"));
                self.hit("debug:row:1/self");
                println!("DEBUGGER VARIABLES PASS a dictionary and a node opened");
                // The running game learns both changes.
                self.click_gutter(CALL);
                self.click_gutter(TICK);
                self.with(|this| assert_eq!(this.script_marks().0, [TICK]));
                test_key("f12", self.window, self.cx);
            }
            11 => {
                if !self.stopped_at("tick", TICK) || self.row("1/health").is_none() {
                    return false;
                }
                self.hit("debug:remove:0");
                self.with(|this| assert!(this.script_marks().0.is_empty()));
                self.hit("debug:DebugContinue");
            }
            12 => {
                if !self.with(|this| this.debugger.can_run(Command::DebugPause)) {
                    return false;
                }
                println!("DEBUGGER BREAKPOINTS PASS added and removed while the game is stopped");
                self.hit("debug:view:Game");
            }
            13 => {
                if !self.with(|this| this.debugger.has_node("Player")) {
                    return false;
                }
                self.hit("game:node:Player");
            }
            14 => {
                if self.row("node/rotation").is_none() {
                    return false;
                }
                self.change_in_game("rotation", "(0, 90/2, 0)");
            }
            15 => {
                // The rows only hold what the game sends back.
                if self.row("node/rotation").as_deref() != Some("(0.0, 45.0, 0.0)°") {
                    return false;
                }
                self.change_in_game("Members/health", "100000");
            }
            16 => {
                if self.row("node/Members/health").and_then(|health| health.parse::<i64>().ok()).is_none_or(|health| health <= 100_000) {
                    return false;
                }
                assert_eq!(self.row("node/visible").as_deref(), Some("true"));
                self.hit("game:eye:Player");
            }
            17 => {
                if self.row("node/visible").as_deref() != Some("false") {
                    return false;
                }
                println!("DEBUGGER GAME PASS an angle, a script variable that the game goes on with, and a hidden node");
                self.hit("debug:view:Profiler");
                self.hit("profiler:record");
            }
            18 => {
                let (frames, calls) = self.with(|this| this.debugger.measured("tick"));
                if frames < 30 {
                    return false;
                }
                assert!(calls.is_some_and(|calls| (calls - 1.).abs() < 0.2), "one call by frame: {calls:?}");
                self.hit("profiler:record");
                // The middle of the graph has no frame yet: the click picks nothing.
                self.hit("profiler:graph");
                self.with(|this| assert_eq!(this.debugger.picked_frame().is_some(), this.debugger.measured("tick").0 > 300));
                self.hit("profiler:line:tick");
                self.with(|this| {
                    let line = this.script.open.as_ref().unwrap().buffer.cursor.line;
                    assert!((TICK - 1..=TICK).contains(&line), "tick is on line {TICK}, not {line}");
                });
                println!("DEBUGGER PROFILER PASS the functions of each frame, and their line in the script");
                self.hit("debug:DebugPause");
            }
            19 => {
                if !self.with(|this| this.debugger.stopped()) {
                    return false;
                }
                println!("DEBUGGER PAUSE PASS the running game stops");
                test_key("f12", self.window, self.cx);
            }
            20 => {
                if !self.with(|this| this.debugger.can_run(Command::DebugPause)) {
                    return false;
                }
                self.click_gutter(TICK);
                self.with(|this| {
                    let open = this.script.open.as_mut().unwrap();
                    open.buffer.set_cursor(Pos::new(TICK, 0), false);
                    open.buffer.insert("\tvar bonus := 20\n");
                });
                self.draw();
                self.with(|this| {
                    assert_eq!(this.script_marks().0, [TICK + 1], "the breakpoint follows its line");
                    assert!(this.save_script());
                });
            }
            21 => {
                if !self.stopped_at("tick", TICK + 1) {
                    if self.with(|this| this.debugger.stopped()) {
                        test_key("f12", self.window, self.cx);
                    }
                    return false;
                }
                if self.row("0/bonus").is_none() {
                    return false;
                }
                assert_eq!(self.row("0/bonus").as_deref(), Some("20"));
                println!("DEBUGGER RELOAD PASS the running game takes the saved script and its moved breakpoint");
                self.with(|this| {
                    this.toggle_breakpoint_at(Some(TICK + 1));
                    let open = this.script.open.as_mut().unwrap();
                    open.buffer.set_cursor(Pos::new(TICK + 1, 0), false);
                    open.buffer.insert("\tvar nobody: Node = null\n\tnobody.queue_free()\n");
                    assert!(this.save_script());
                });
                test_key("f12", self.window, self.cx);
            }
            22 => {
                if self.with(|this| !this.debugger.reason().is_some_and(|reason| reason.contains("queue_free"))) || self.row("0/nobody").is_none() {
                    return false;
                }
                self.with(|this| assert_eq!(this.script_marks().1, Some(TICK + 2), "the line of the error"));
                assert_eq!(self.row("0/nobody").as_deref(), Some("null"));
                println!("DEBUGGER ERROR PASS an error of the game stops it on its line");
                test_key("f8", self.window, self.cx);
            }
            23 => {
                if self.with(|this| this.launching()) {
                    return false;
                }
                self.with(|this| {
                    assert!(!this.debugger.stopped() && this.script_marks() == (Vec::new(), None), "nothing stays after the game");
                    assert!(!this.document.dirty());
                    assert_eq!(this.script.open.as_ref().unwrap().resource, SCRIPT);
                });
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < 24 {
                super::turn(&entity, cx, 50).await;
                cx.update(|window, cx| {
                    entity
                        .update(cx, |this, _| assert!(start.elapsed() < Duration::from_secs(100), "debugger step {step}: {}", this.status))
                        .unwrap();
                    if (Test { entity: &entity, window, cx }).debugger_step(step) {
                        step += 1;
                    }
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
