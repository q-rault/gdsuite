//! The `late` mode: Godot answers a selection 300 ms late, and the user does not
//! wait. Each step clicks and acts at once, then checks which node changed.
//! `tests/late_answers.py` adds the delay to the copy of the preview this test
//! runs: the editor itself has none.

use super::materials::Test;
use crate::commands::Command;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const FIRST: &str = "ExtraFloor1";
const SECOND: &str = "ExtraFloor2";

/// The selection to see at every moment until the next step.
type Kept = Option<&'static str>;

impl Test<'_> {
    fn click_row(&mut self, path: &str) {
        self.with(|this| {
            let index = this.nodes.iter().position(|node| node.path == path).unwrap_or_else(|| panic!("{path} is not in the tree"));
            this.tree_scroll.scroll_to_item(index, gpui::ScrollStrategy::Center);
            this.test.points.clear();
        });
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
        let at = self.with(|this| this.test.points[&format!("row:{path}")]);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    /// Clicks a node of the tree. Godot's answer is still on its way.
    fn late_row(&mut self, path: &str) {
        self.click_row(path);
        self.with(|this| assert!(!this.selecting.settled(), "the answer to {path} was not late"));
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
                self.scene_has("ExtraFloor1Copy", true);
                self.scene_has("ExtraFloor2Copy", false);
                println!("LATE DUPLICATE PASS the node just clicked");
                self.run_now(Command::Undo);
            }
            3 => {
                self.scene_has("ExtraFloor1Copy", false);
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
                self.with(|this| assert!(this.busy() && !this.selecting.settled(), "only Godot knows what the click hits"));
            }
            15 => {
                self.scene_has("ExtraFloor1Copy", true);
                self.scene_has("ExtraFloor2Copy", false);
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
                self.scene_has("ExtraFloor1Copy", true);
                self.scene_has(SECOND, false);
                self.run_now(Command::Undo);
            }
            22 => self.run_now(Command::Undo),
            23 => {
                self.scene_has("ExtraFloor1Copy", false);
                self.scene_has(SECOND, true);
                println!("LATE RELOAD PASS a click during a reload");
                self.click_row(FIRST);
                self.run_now(Command::Delete);
                self.click_row(FIRST);
                self.run_now(Command::Duplicate);
            }
            24 => {
                self.scene_has(FIRST, false);
                self.scene_has("ExtraFloor1Copy", false);
                self.scene_has("ExtraFloor2Copy", false);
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
                self.with(|this| assert!(!this.revival.active() && this.selecting.settled(), "{}", this.status));
                assert_eq!(self.selected(), [SECOND]);
                self.late_row(FIRST);
                self.run_now(Command::Duplicate);
            }
            31 => {
                self.scene_has("ExtraFloor1Copy", true);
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
                self.with(|this| assert!(this.tree_dragging && this.selected_paths.as_slice() == [SECOND]));
                test_key("escape", self.window, self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            35 => {
                assert_eq!(self.selected(), [SECOND]);
                self.with(|this| assert!(!this.tree_dragging && !this.document.dirty(), "{}", this.status));
                println!("LATE DRAG PASS a node dragged from the tree is not selected");
            }
            _ => unreachable!(),
        }
        None
    }
}

const STEPS: usize = 36;

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            let mut kept = None;
            while step < STEPS {
                cx.background_executor().timer(Duration::from_millis(20)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < Duration::from_secs(80), "late step {step}: {}", this.status);
                            if let Some(path) = kept {
                                assert_eq!(this.selected_paths.as_slice(), [path], "an older answer replaced the selection");
                            }
                            this.busy()
                                || this.revival.active()
                                || !this.selecting.settled()
                                || this.properties.pending.is_some()
                                || this.properties.pending_edit.is_some()
                                // Asked for just before.
                                || step == 14 && !this.test.points.contains_key("probe")
                                || step == 18 && !this.test.points.contains_key("probe")
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    kept = (Test { entity: &entity, window, cx }).late_step(step);
                    window.refresh();
                    step += 1;
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
