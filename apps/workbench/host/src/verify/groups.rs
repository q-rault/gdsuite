//! The `groups` mode, in Godot's interface: what locks a node and what groups
//! its children, with Godot's keys and clicks in the view, then the Groupes
//! panel, for the scene and for the project, and the lines of Historique.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::layout::Panel;
use crate::{TestInput, Workbench, demo, run_test_input, test_key, test_text};
use gpui::{App, WeakEntity, Window};

const STEPS: usize = 24;
/// The middle of the box, then of the wall in the tower.
const PLACES: &str = "[[-2, 0, 0], [2, 0, 0]]";
const BOX: usize = 0;
const WALL: usize = 1;
const LOCK: &str = "metadata/_edit_lock_ = true";
const GROUP: &str = "metadata/_edit_group_ = true";

impl Interface<'_> {
    fn click_place(&mut self, index: usize) {
        let at = self.place_of(index);
        self.show(Some(at));
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn lacks(&mut self, line: &str) {
        self.with(|this| assert!(!this.document.text().contains(line), "{line} is still there"));
    }

    fn project_file(&mut self) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join("project.godot")).unwrap())
    }

    pub(super) fn type_field(&mut self, field: &str, text: &str) {
        self.draw();
        let at = self.with(|this| this.properties.verify_points[field]);
        run_test_input(TestInput::Click(at), self.window, self.cx);
        test_text(text, self.window, self.cx);
        self.show(None);
        test_key("enter", self.window, self.cx);
        self.with(|this| assert!(this.number_input.is_none(), "{}", this.status));
    }

    fn done(&mut self) -> usize {
        self.with(|this| this.document.steps().1)
    }

    fn groups(&mut self, step: usize) -> bool {
        match step {
            0 => {
                if !self.selected(&["."]) {
                    self.select_nodes(&["."]);
                    return false;
                }
                // Everything in view, then the box alone.
                self.with(|this| this.send("frame"));
                self.select_nodes(&["Box"]);
                self.ask_places_at(PLACES);
            }
            1 => {
                if self.with(|this| this.test.places.is_none()) || !self.selected(&["Box"]) {
                    return false;
                }
                demo::clip("lock-group");
                self.show(None);
                self.key("cmd-l");
            }
            2 => {
                self.holds(LOCK);
                self.select_nodes(&["Lamp"]);
            }
            3 => {
                self.click_place(BOX);
                // Its answer comes after what the click may select.
                self.ask_places_at(PLACES);
            }
            4 => {
                if self.with(|this| this.test.places.is_none()) {
                    return false;
                }
                assert!(self.selected(&["Lamp"]), "a click on a locked node changes nothing");
                self.click_place(WALL);
            }
            5 => {
                if !self.selected(&["Tower/Wall"]) {
                    return false;
                }
                println!("GROUPS LOCK PASS ⌘L, and a click in the view leaves the node alone");
                self.select_nodes(&["Tower"]);
            }
            6 => {
                if !self.selected(&["Tower"]) {
                    return false;
                }
                self.key("cmd-g");
            }
            7 => {
                self.holds(GROUP);
                self.select_nodes(&["Lamp"]);
            }
            8 => self.click_place(WALL),
            9 => {
                if !self.selected(&["Tower"]) {
                    return false;
                }
                self.show(None);
                println!("GROUPS CHILDREN PASS ⌘G, and a click on the wall takes its tower");
                self.press("Lock:Box");
            }
            10 => {
                self.lacks(LOCK);
                assert!(self.selected(&["Tower"]), "the selection stays");
                self.key("cmd-shift-g");
            }
            11 => {
                self.lacks(GROUP);
                demo::clip_end();
                println!("GROUPS ROW PASS a click on the lock of a row takes it off, ⇧⌘G ungroups");
                self.select_nodes(&["Box", "Tower"]);
            }
            12 => {
                if !self.selected(&["Box", "Tower"]) {
                    return false;
                }
                demo::clip("node-groups");
                self.press("dock:Groupes");
                self.shows(&[Panel::Groups]);
                self.press("group:walls");
            }
            13 => {
                self.holds("unique_id=2 groups=[\"walls\"]]");
                self.show(None);
                self.type_field("groups:new", "solides");
            }
            14 => {
                self.holds("groups=[\"solides\", \"walls\"]");
                println!("GROUPS NEW PASS a mixed group for both nodes, then a new one");
                self.press("group-rename:walls");
                self.with(|this| assert!(this.number_input.is_some()));
                test_text("murs", self.window, self.cx);
                test_key("enter", self.window, self.cx);
            }
            15 => {
                self.lacks("walls");
                self.holds("unique_id=4 groups=[\"murs\"]");
                self.press("group-convert:murs");
            }
            16 => {
                assert!(self.project_file().contains("[global_group]\n\nmurs=\"\"\n"), "{}", self.project_file());
                self.show(None);
                demo::clip_end();
                self.press("group-delete:murs");
            }
            17 => {
                self.lacks("murs");
                assert!(!self.project_file().contains("global_group"));
                println!("GROUPS PROJECT PASS renamed everywhere, given to the project, then deleted");
                self.select_nodes(&["Lamp"]);
            }
            18 => {
                if !self.selected(&["Lamp"]) {
                    return false;
                }
                self.press("group:lights");
                self.with(|this| assert!(!this.busy() && this.status.contains("vient d’une autre scène"), "{}", this.status));
                println!("GROUPS INHERITED PASS a group of the instanced scene stays");
                self.press("dock:Historique");
                self.shows(&[Panel::History]);
                // Every line in view.
                self.command(Command::TogglePanel(Panel::Scene));
                demo::clip("history");
                self.show(None);
                assert_eq!(self.done(), 8);
                self.with(|this| {
                    let (steps, _) = this.document.steps();
                    assert_eq!((steps[0].as_str(), steps[1].as_str(), steps[4].as_str()), ("Verrou · Box", "Regroupement · Tower", "Groupe +walls · 2 nœuds"));
                });
                self.press("step:scene:2");
            }
            19 => {
                if self.with(|this| this.goal.is_some()) {
                    return false;
                }
                assert_eq!(self.done(), 2);
                self.holds(LOCK);
                self.holds(GROUP);
                self.show(None);
                self.press("step:scene:8");
            }
            20 => {
                if self.with(|this| this.goal.is_some()) {
                    return false;
                }
                assert_eq!(self.done(), 8);
                self.lacks("murs");
                self.press("step:project:0");
            }
            21 => {
                if self.with(|this| this.goal.is_some()) {
                    return false;
                }
                self.press("step:scene:0");
            }
            22 => {
                if self.with(|this| this.goal.is_some()) {
                    return false;
                }
                self.show(None);
                demo::clip_end();
                self.with(|this| assert!(!this.document.dirty(), "back to the start"));
            }
            23 => println!("GROUPS HISTORY PASS a click goes to any edit, back and forward"),
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "GROUPS", STEPS, |test, step| test.groups(step));
}
