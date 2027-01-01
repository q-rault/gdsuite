//! The `late` mode: Godot answers a selection 300 ms late, and the user does not
//! wait. Each step clicks and acts at once, then checks which node changed. The
//! cases that follow the steps run in a 3D scene, then in a 2D one.
//! `tests/late_answers.py` adds the delay to the copy of the preview this test
//! runs: the editor itself has none.

use super::materials::Test;
use crate::commands::Command;
use crate::editing::waiting::LIMIT;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, MouseButton, Pixels, PlatformInput, Point, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const FIRST: &str = "ExtraFloor1";
const SECOND: &str = "ExtraFloor2";
/// The copy of either of them. Its place tells which one: right after it.
const COPY: &str = "ExtraFloor3";

/// Another node of both scenes.
const THIRD: &str = "Label3D";

const FLAT: &str = "late/plan.tscn";

fn settled(this: &Workbench) -> bool {
    !this.selecting.awaiting() && this.waiting.is_empty()
}

/// The selection to see at every moment until the next step.
type Kept = Option<&'static str>;

/// What was found to act on another node, or to be lost.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Overtaken,
    Snapped,
    Renamed,
    Menu,
    Pressed,
    Undone,
    Saved,
    Escaped,
    Lost,
    /// A click in the tree alone, behind a lost answer.
    Expired,
}

const CASES: [Case; 10] = [
    Case::Overtaken,
    Case::Snapped,
    Case::Renamed,
    Case::Menu,
    Case::Pressed,
    Case::Undone,
    Case::Saved,
    Case::Escaped,
    Case::Lost,
    Case::Expired,
];

#[derive(Default)]
struct Cases {
    index: usize,
    moment: usize,
    flat: bool,
    /// The scene before the case.
    text: String,
    acted: Option<Instant>,
    /// How long something waited after the act.
    waited: Option<Duration>,
}

impl Cases {
    /// Whether the place of a node in the view was asked for, and not told yet.
    fn probing(&self, this: &mut Workbench) -> bool {
        if !matches!(self.moment, 2 | 3) || self.index >= CASES.len() {
            return false;
        }
        let Some(at) = this.test.points.get("probe").copied() else {
            return true;
        };
        this.test.points.insert(format!("view:{}", [FIRST, SECOND][self.moment - 2]), at);
        false
    }
}

impl Test<'_> {
    fn row_point(&mut self, path: &str) -> Point<Pixels> {
        self.with(|this| {
            let index = this.nodes.iter().position(|node| node.path == path).unwrap_or_else(|| panic!("{path} is not in the tree"));
            this.tree_scroll.scroll_to_item(index, gpui::ScrollStrategy::Center);
            this.test.points.retain(|name, _| !name.starts_with("row:"));
        });
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
        self.with(|this| this.test.points[&format!("row:{path}")])
    }

    fn click_row(&mut self, path: &str) {
        let at = self.row_point(path);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn button(&mut self, button: MouseButton, position: Point<Pixels>, down: bool) {
        let modifiers = gpui::Modifiers::default();
        let input = if down {
            PlatformInput::MouseDown(gpui::MouseDownEvent { button, position, modifiers, click_count: 1, ..Default::default() })
        } else {
            PlatformInput::MouseUp(gpui::MouseUpEvent { button, position, modifiers, click_count: 1 })
        };
        self.window.dispatch_event(input, self.cx);
    }

    fn key(&mut self, key: &str) {
        test_key(key, self.window, self.cx);
    }

    /// Clicks in the view, on a node whose place was asked for before the case.
    fn view(&mut self, path: &str) {
        let at = self.with(|this| this.test.points[&format!("view:{path}")]);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn there(&mut self) -> [bool; 2] {
        [FIRST, SECOND].map(|name| self.with(|this| this.document.text().contains(&format!("[node name=\"{name}\""))))
    }

    fn check(&mut self, right: bool, what: &str) {
        let status = self.with(|this| format!("{} · {:?}", this.status, this.selected_paths));
        assert!(right, "{what}: {status}");
    }

    /// Whether what waits is dropped after `LIMIT`, as for the user.
    fn test_limit(&mut self, tested: bool) {
        self.with(|this| this.waiting.limit_tested = tested);
    }

    /// What the user does, without a pause. `FIRST` is selected.
    fn act(&mut self, case: Case) {
        self.test_limit(matches!(case, Case::Lost | Case::Expired));
        match case {
            Case::Overtaken => {
                self.view(SECOND);
                self.key("backspace");
                self.view(FIRST);
            }
            Case::Snapped => {
                self.click_row(FIRST);
                self.key("pagedown");
                self.key("backspace");
                self.view(SECOND);
            }
            Case::Renamed => {
                self.view(SECOND);
                self.key("f2");
                self.key("backspace");
            }
            Case::Menu => {
                let at = self.row_point(SECOND);
                run_test_input(TestInput::ShiftClick(at), self.window, self.cx);
                if self.with(|this| this.canvas_scene()) {
                    self.view(SECOND);
                } else {
                    // A click in the 3D view keeps one node. This waits for Godot too.
                    self.key("pagedown");
                }
                self.click_row(THIRD);
                let at = self.row_point(FIRST);
                self.button(MouseButton::Right, at, true);
                self.button(MouseButton::Right, at, false);
            }
            Case::Pressed => {
                let at = self.row_point(SECOND);
                self.button(MouseButton::Left, at, true);
                self.key("backspace");
                self.button(MouseButton::Left, at, false);
            }
            Case::Undone => {
                self.key("cmd-d");
                self.key("cmd-z");
            }
            Case::Saved => {
                self.view(SECOND);
                self.key("backspace");
                self.key("cmd-s");
            }
            Case::Escaped => {
                self.view(SECOND);
                self.key("backspace");
                self.key("escape");
            }
            Case::Lost => {
                self.with(|this| this.send("lose_answer"));
                self.view(SECOND);
                self.key("backspace");
            }
            Case::Expired => {
                self.with(|this| this.send("lose_answer"));
                self.view(SECOND);
                self.click_row(THIRD);
                self.with(|this| assert!(!this.waiting.is_empty(), "the click in the tree did not wait"));
            }
        }
    }

    fn outcome(&mut self, case: Case, waited: Option<Duration>) {
        self.test_limit(false);
        let there = self.there();
        match case {
            Case::Overtaken => {
                let selected = self.selected();
                self.check(there == [true, false] && selected == [FIRST], "Delete, then the click after it");
            }
            Case::Snapped => self.check(there == [false, true], "a later click in the view changed what Delete was for"),
            Case::Renamed => {
                let named = self.with(|this| this.rename_input.as_ref().map(|input| (input.path.clone(), input.text.clone())));
                self.check(there == [true, true] && named == Some((SECOND.into(), String::new())), "the field did not take the key");
                self.key("escape");
            }
            Case::Menu => {
                let selected = self.selected();
                self.check(selected == [FIRST], "a right click forgot the click before it");
                self.key("escape");
            }
            Case::Pressed => self.check(there == [true, false], "a pressed row was not selected"),
            Case::Undone => {
                let clean = self.with(|this| !this.document.dirty() && !this.document.text().contains(COPY));
                self.check(clean, "Undo was lost while Duplicate loaded");
            }
            Case::Saved => {
                let saved = self.with(|this| !this.document.dirty());
                self.check(saved && there == [true, false], "the scene was saved before the deletion");
            }
            Case::Escaped => {
                self.check(there == [true, true], "Escape did not cancel what waited");
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), [SECOND]));
            }
            Case::Lost => {
                self.check(there == [true, true], "an action whose answer was lost was done");
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), [FIRST], "{}", this.status));
            }
            Case::Expired => {
                let selected = self.selected();
                let limit = LIMIT + crate::verify::patience(1) / 2;
                self.check(waited.is_some_and(|waited| waited < limit) && selected == [FIRST], &format!("the click waited for {waited:?}"));
            }
        }
        println!("LATE {case:?} {} PASS", if self.with(|this| this.canvas_scene()) { "2D" } else { "3D" });
    }

    /// One moment of the cases. Returns false once they are all done.
    fn next(&mut self, cases: &mut Cases) -> bool {
        let Some(case) = CASES.get(cases.index).copied() else {
            if cases.flat {
                return false;
            }
            *cases = Cases { flat: true, ..Default::default() };
            self.with(|this| this.open_tab(Path::new(FLAT)).unwrap());
            return true;
        };
        if cases.flat && case == Case::Snapped {
            // Page Down is for 3D nodes.
            cases.index += 1;
            return true;
        }
        match cases.moment {
            0 => {
                cases.text = self.with(|this| this.document.text().to_owned());
                self.click_row(FIRST);
            }
            1 | 2 => {
                let name = [FIRST, SECOND][cases.moment - 1];
                self.with(|this| {
                    this.test.points.remove("probe");
                    this.send(&format!("selection_probe {name}"));
                });
            }
            3 => {
                self.act(case);
                cases.acted = Some(Instant::now());
            }
            4 => self.outcome(case, cases.waited),
            _ => {
                // As it was, for the next case.
                let (same, dirty) = self.with(|this| (this.document.text() == cases.text, this.document.dirty()));
                match (same, dirty) {
                    (false, _) => self.run_now(Command::Undo),
                    (true, true) => self.run_now(Command::Save),
                    (true, false) => *cases = Cases { index: cases.index + 1, flat: cases.flat, ..Default::default() },
                }
                return true;
            }
        }
        cases.moment += 1;
        true
    }

    /// Clicks a node of the tree. Godot's answer is still on its way.
    fn late_row(&mut self, path: &str) {
        self.click_row(path);
        self.with(|this| assert!(!settled(this), "the answer to {path} was not late"));
    }

    /// Runs a command before the next message of Godot, and before the next line here.
    fn run_now(&mut self, command: Command) {
        let window = &mut *self.window;
        self.entity.update(self.cx, |this, cx| this.run_command(command, window, cx)).unwrap();
    }

    fn selected(&mut self) -> Vec<String> {
        self.with(|this| this.selected_paths.to_vec())
    }

    fn scene_has(&mut self, name: &str, there: bool) {
        assert_eq!(self.copied(name), [there; 2], "{name}: {}", self.with(|this| this.status.clone()));
    }

    fn first_is_copied(&mut self) {
        self.scene_has(COPY, true);
        let next = self.with(|this| this.nodes.iter().skip_while(|node| node.path != FIRST).nth(1).map(|node| node.path.clone()));
        assert_eq!(next.as_deref(), Some(COPY), "another node was copied");
    }

    fn hidden(&mut self, path: &str) -> bool {
        self.with(|this| this.nodes.iter().find(|node| node.path == path).unwrap().visible == Some(false))
    }

    /// Clicks a node in the view, where Godot said it is.
    fn view_click(&mut self) {
        let at = self.with(|this| this.test.points["probe"]);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn late_step(&mut self, step: usize) -> Kept {
        match step {
            0 => self.late_row(SECOND),
            1 => {
                self.late_row(FIRST);
                self.run_now(Command::Duplicate);
                self.with(|this| assert!(this.busy(), "Duplicate did nothing: {}", this.status));
            }
            2 => {
                self.first_is_copied();
                println!("LATE DUPLICATE PASS the node just clicked");
                self.run_now(Command::Undo);
            }
            3 => {
                self.scene_has(COPY, false);
                self.click_row(SECOND);
            }
            4 => {
                self.late_row(FIRST);
                test_key("backspace", self.window, self.cx);
            }
            5 => {
                self.scene_has(FIRST, false);
                self.scene_has(SECOND, true);
                println!("LATE DELETE PASS the node just clicked");
                self.run_now(Command::Undo);
            }
            6 => self.click_row(SECOND),
            7 => {
                self.late_row(FIRST);
                self.with(|this| this.test.visibility_button = None);
                for _ in 0..2 {
                    self.window.draw(self.cx).clear(self.cx);
                }
                self.with(|this| assert!(this.find_property("cast_shadow").is_none(), "the inspector still has the last node's values"));
                let at = self.with(|this| this.test.visibility_button.expect("visibility control was not drawn"));
                run_test_input(TestInput::Click(at), self.window, self.cx);
            }
            8 => {
                assert_eq!([self.hidden(FIRST), self.hidden(SECOND)], [true, false]);
                self.run_now(Command::Undo);
            }
            9 => self.click_row(SECOND),
            10 => {
                // By its name, as the switches of an inherited node do.
                self.late_row(FIRST);
                self.with(|this| this.edit_property("cast_shadow", serde_json::json!(0))).unwrap();
            }
            11 => {
                let text = self.with(|this| this.document.text().to_owned());
                let node = |name: &str| text.split("\n[").find(|part| part.starts_with(&format!("node name=\"{name}\""))).unwrap().to_owned();
                assert!(node(FIRST).contains("cast_shadow = 0") && !node(SECOND).contains("cast_shadow"), "{}\n{}", node(FIRST), node(SECOND));
                println!("LATE INSPECTOR PASS a switch and a property of the node just clicked");
                self.run_now(Command::Undo);
            }
            12 => {
                // The answer to the first click comes after the second click.
                self.late_row(FIRST);
                self.late_row(SECOND);
                return Some(SECOND);
            }
            13 => {
                assert_eq!(self.selected(), [SECOND]);
                println!("LATE ORDER PASS an older answer changes nothing");
                self.with(|this| {
                    this.selected_paths.iter().for_each(|path| assert_eq!(path, SECOND));
                    assert!(this.pose.is_some(), "the last answer gives the pose");
                    this.send(&format!("selection_probe {FIRST}"));
                });
            }
            14 => {
                self.view_click();
                self.run_now(Command::Duplicate);
                self.with(|this| assert!(this.busy() && !settled(this), "only Godot knows what the click hits"));
            }
            15 => {
                self.first_is_copied();
                self.run_now(Command::Undo);
            }
            16 => self.click_row(SECOND),
            17 => {
                // Clicks in the view, then in the tree.
                self.with(|this| this.send(&format!("selection_probe {FIRST}")));
            }
            18 => {
                self.view_click();
                self.click_row(SECOND);
                self.run_now(Command::Delete);
            }
            19 => {
                self.scene_has(FIRST, true);
                self.scene_has(SECOND, false);
                println!("LATE VIEW PASS what follows a click in the view waits for it, in order");
                self.run_now(Command::Undo);
            }
            20 => {
                // While Godot loads the copy, whose answer selects it.
                self.click_row(FIRST);
                self.run_now(Command::Duplicate);
                self.click_row(SECOND);
                self.run_now(Command::Delete);
            }
            21 => {
                self.first_is_copied();
                self.scene_has(SECOND, false);
                self.run_now(Command::Undo);
            }
            22 => self.run_now(Command::Undo),
            23 => {
                self.scene_has(COPY, false);
                self.scene_has(SECOND, true);
                println!("LATE RELOAD PASS a click during a reload");
                self.click_row(FIRST);
                self.run_now(Command::Delete);
                self.click_row(FIRST);
                self.run_now(Command::Duplicate);
            }
            24 => {
                self.scene_has(FIRST, false);
                self.scene_has(COPY, false);
                self.with(|this| assert!(this.status.contains("n’est plus dans la scène"), "{}", this.status));
                println!("LATE DELETED PASS an action on a node that went away does nothing");
                self.run_now(Command::Undo);
            }
            25 => {
                // Godot does not have this node, and says so.
                self.click_row(SECOND);
                self.with(|this| {
                    let mut nodes = this.nodes.to_vec();
                    let mut ghost = nodes.iter().find(|node| node.path == FIRST).unwrap().clone();
                    ghost.path = "Fantome".into();
                    nodes.push(ghost);
                    this.nodes = std::sync::Arc::new(nodes);
                    this.select("Fantome", false);
                    assert_eq!(this.selection, "Fantome");
                });
            }
            26 => {
                assert!(self.selected().is_empty());
                self.run_now(Command::Delete);
                self.with(|this| assert!(!this.busy()));
                println!("LATE REFUSAL PASS Godot has the last word");
            }
            27 => {
                self.late_row(FIRST);
                self.with(|this| this.open_tab(Path::new("coin/coin.tscn")).unwrap());
            }
            28 => {
                self.with(|this| assert!(this.scene == "coin/coin.tscn" && this.selected_paths.is_empty()));
                self.with(|this| this.switch_tab(0).unwrap());
            }
            29 => {
                assert_eq!(self.selected(), [FIRST]);
                println!("LATE TAB PASS each scene keeps its own selection");
                self.late_row(SECOND);
                self.entity.update(self.cx, |this, cx| this.restart_preview(cx)).unwrap();
            }
            30 => {
                self.with(|this| assert!(!this.revival.active() && settled(this), "{}", this.status));
                assert_eq!(self.selected(), [SECOND]);
                self.late_row(FIRST);
                self.run_now(Command::Duplicate);
            }
            31 => {
                self.first_is_copied();
                println!("LATE RESTART PASS the selection survives, and the next one is answered");
                self.run_now(Command::Undo);
            }
            32 => self.with(|this| assert!(!this.document.dirty(), "{}", this.status)),
            33 => self.click_row(SECOND),
            34 => {
                // The inspector keeps the fields a node can be dropped on.
                self.click_row(SECOND);
                let (start, end) = self.with(|this| (this.test.points[&format!("row:{FIRST}")], this.inspector_pane.center()));
                run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
                self.with(|this| {
                    assert!(this.tree_dragging && this.selected_paths.as_slice() == [FIRST]);
                    assert_eq!((this.inspected().path.as_str(), this.properties.path.as_deref()), (SECOND, Some(SECOND)));
                });
                test_key("escape", self.window, self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            35 => {
                assert_eq!(self.selected(), [FIRST]);
                self.with(|this| assert!(!this.tree_dragging && !this.document.dirty() && this.properties.path.as_deref() == Some(FIRST), "{}", this.status));
                println!("LATE DRAG PASS the inspector keeps the last node until a drag ends");
                self.click_row(SECOND);
                self.with(|this| this.test.visibility_button = None);
                for _ in 0..2 {
                    self.window.draw(self.cx).clear(self.cx);
                }
                self.with(|this| this.send(&format!("selection_probe {FIRST}")));
            }
            36 => {
                // The switch was the one of the node shown when it was clicked.
                self.view_click();
                let at = self.with(|this| this.test.visibility_button.expect("visibility control was not drawn"));
                run_test_input(TestInput::Click(at), self.window, self.cx);
            }
            37 => {
                assert_eq!([self.hidden(FIRST), self.hidden(SECOND)], [false, false]);
                assert_eq!(self.selected(), [FIRST]);
                println!("LATE PANEL PASS a click on the inspector of another node does nothing");
            }
            38 => {
                // Godot needs longer for this copy than anything may wait.
                let delay = LIMIT + Duration::from_secs(1);
                self.test_limit(true);
                self.with(|this| this.send(&format!("late_reload {}", delay.as_millis())));
                self.run_now(Command::Duplicate);
                self.click_row(SECOND);
                self.run_now(Command::Delete);
            }
            39 => {
                self.test_limit(false);
                self.first_is_copied();
                self.scene_has(SECOND, true);
                self.with(|this| assert!(this.status.starts_with("Nœud dupliqué. ") && this.status.contains("annulées"), "the lost Delete was not told: {}", this.status));
                self.with(|this| this.send("late_reload 0"));
                self.run_now(Command::Undo);
            }
            40 => {
                self.scene_has(COPY, false);
                println!("LATE DROPPED PASS what waited too long is dropped, and the user knows");
            }
            _ => unreachable!(),
        }
        None
    }
}

const STEPS: usize = 41;

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            let mut kept = None;
            let mut cases = Some(Cases::default());
            while cases.is_some() {
                cx.background_executor().timer(Duration::from_millis(20)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(150), "late step {step}: {}", this.status);
                            if let Some(path) = kept {
                                assert_eq!(this.selected_paths.as_slice(), [path], "an older answer replaced the selection");
                            }
                            if let Some(cases) = cases.as_mut()
                                && let Some(acted) = cases.acted
                                && this.waiting.is_empty()
                            {
                                cases.waited.get_or_insert(acted.elapsed());
                            }
                            this.busy()
                                || this.revival.active()
                                || !settled(this)
                                || this.properties.pending.is_some()
                                || this.properties.pending_edit.is_some()
                                // Asked for just before.
                                || step == 14 && !this.test.points.contains_key("probe")
                                || matches!(step, 18 | 36) && !this.test.points.contains_key("probe")
                                || step == STEPS && cases.as_ref().is_some_and(|cases| cases.probing(this))
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    let mut test = Test { entity: &entity, window, cx };
                    if step < STEPS {
                        kept = test.late_step(step);
                        step += 1;
                    } else {
                        cases = cases.take().and_then(|mut cases| test.next(&mut cases).then_some(cases));
                    }
                    window.refresh();
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
