//! The `tree` mode: several nodes renamed and given another class from their
//! dialogs, a branch saved as a scene, a unique name, and another root. Godot
//! then writes both scenes again, line for line.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::{Workbench, demo, test_text};
use gpui::{App, WeakEntity, Window};
use std::path::Path;

const STEPS: usize = 21;
const BRANCH: &str = "tree/car.tscn";

impl Interface<'_> {
    fn live_tree(&mut self) -> Vec<String> {
        self.with(|this| this.live_paths())
    }

    /// Whether exactly these nodes are selected. Asks for them otherwise.
    fn held_nodes(&mut self, nodes: &[&str]) -> bool {
        let held = self.chosen() == nodes;
        if !held {
            self.with(|this| {
                for (index, node) in nodes.iter().enumerate() {
                    this.select(node, index > 0);
                }
            });
        }
        held
    }

    fn hold_on(&mut self, time: u32) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, time, None);
        }
    }

    fn tree_tools(&mut self, step: usize) -> bool {
        if !self.with(|this| this.tree_settled()) {
            return false;
        }
        match step {
            0 => self.command(Command::ChangeType),
            1 => {
                // Without the dialog, Escape would clear the selection.
                if self.with(|this| this.node_classes.dialog.is_some()) {
                    self.key("escape");
                }
                if !self.with(|this| this.create_rows().is_empty() && this.live_paths().len() == 9) || !self.held_nodes(&["Lamp", "Lamp2"]) {
                    return false;
                }
                demo::clip("tree-tools");
                self.command(Command::BatchRename);
                test_text("Lamp", self.window, self.cx);
                self.key("tab");
                test_text("Post", self.window, self.cx);
                self.hold_on(900);
                self.key("enter");
            }
            2 => {
                assert_eq!(self.live_tree()[3..5], ["Post", "Post2"], "{}", self.with(|this| this.status.clone()));
                self.holds("target = NodePath(\"../Post\")");
                println!("TREE RENAME PASS two nodes at once, and the path to one of them");
                self.command(Command::ChangeType);
            }
            3 => {
                if !self.with(|this| this.create_rows().contains(&"Node2D".to_owned())) {
                    return false;
                }
                assert_eq!(self.with(|this| this.create_chosen().to_owned()), "Node2D", "it starts from the class they have");
                test_text("PointLight2D", self.window, self.cx);
                self.hold_on(900);
                self.key("enter");
            }
            4 => {
                self.holds("[node name=\"Post\" type=\"PointLight2D\" parent=\".\" unique_id=4 groups=[\"lamps\"]]\nposition = Vector2(120, 40)\n");
                self.holds("[node name=\"Post2\" type=\"PointLight2D\"");
                self.key("cmd-z");
            }
            5 => {
                self.holds("[node name=\"Post\" type=\"Node2D\"");
                self.key("cmd-shift-z");
            }
            6 => {
                self.holds("[node name=\"Post\" type=\"PointLight2D\"");
                if !self.held_nodes(&["Car"]) {
                    return false;
                }
                self.command(Command::ChangeType);
                test_text("Control", self.window, self.cx);
                self.key("enter");
            }
            7 => {
                let status = self.with(|this| this.status.clone());
                assert!(status.contains("car.gd étend Node2D"), "a script does not fit any class: {status}");
                self.command(Command::ChangeType);
                test_text("CharacterBody2D", self.window, self.cx);
                self.key("enter");
            }
            8 => {
                self.holds("[node name=\"Car\" type=\"CharacterBody2D\" parent=\".\" unique_id=2]\nposition = Vector2(60, 80)\nscript = ExtResource(\"1_car\")\nspeed = 7.0\ntarget = NodePath(\"../Post\")\n");
                println!("TREE TYPE PASS two nodes at once, and one that keeps its script");
                self.with(|this| this.save_branch(Path::new(BRANCH))).unwrap();
            }
            9 => {
                self.holds("unique_id=2 instance=ExtResource(");
                assert!(self.live_tree().contains(&"Car/Wheel".to_owned()), "the instance has what the branch had");
                let file = self.with(|this| std::fs::read_to_string(this.files.root().join(BRANCH))).unwrap();
                assert!(file.contains("[node name=\"Car\" type=\"CharacterBody2D\" unique_id=2]\nscript = ") && !file.contains("position = Vector2(60, 80)"), "{file}");
                self.hold_on(900);
                assert!(self.with(|this| this.save_branch(Path::new("tree/again.tscn"))).is_err(), "it is an instance now");
                self.key("cmd-z");
            }
            10 => {
                self.holds("[node name=\"Car\" type=\"CharacterBody2D\" parent=\".\"");
                self.key("cmd-shift-z");
            }
            11 => {
                self.holds("unique_id=2 instance=ExtResource(");
                if !self.held_nodes(&["Car"]) {
                    return false;
                }
                println!("TREE BRANCH PASS a scene of its own, undone and redone");
                self.command(Command::ShowInFiles);
                self.with(|this| assert_eq!(this.files.selected.as_deref(), Some("car.tscn")));
            }
            12 => {
                if !self.held_nodes(&["Post"]) {
                    return false;
                }
                self.command(Command::UniqueName);
            }
            13 => {
                self.holds("groups=[\"lamps\"]]\nunique_name_in_owner = true\nposition");
                self.command(Command::UniqueName);
            }
            14 => {
                self.with(|this| assert!(!this.document.text().contains("unique_name_in_owner")));
                self.command(Command::UniqueName);
            }
            15 => {
                self.holds("unique_name_in_owner = true");
                if !self.held_nodes(&["Yard"]) {
                    return false;
                }
                println!("TREE UNIQUE PASS turned on, off and on");
                demo::clip_end();
                demo::clip("tree-root");
                self.hold_on(900);
                self.command(Command::MakeRoot);
            }
            16 => {
                assert_eq!(self.live_tree(), [".", "Bench", "Street", "Street/Car", "Street/Car/Wheel", "Street/Post", "Street/Post2", "Street/Player", "Street/Road"], "{}", self.with(|this| this.status.clone()));
                self.holds("tracks/0/path = NodePath(\"../Bench:rotation\")");
                self.hold_on(900);
                self.key("cmd-z");
            }
            17 => {
                assert_eq!(self.live_tree()[0..2], [".", "Car"]);
                self.key("cmd-shift-z");
            }
            18 => {
                assert_eq!(self.live_tree()[1], "Bench");
                println!("TREE ROOT PASS with the paths of the nodes and of an animation");
                demo::clip_end();
            }
            19 => assert!(self.with(|this| this.save())),
            20 => assert!(!self.with(|this| this.document.dirty())),
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "TREE", STEPS, |test, step| test.tree_tools(step));
}
