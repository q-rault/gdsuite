//! The `follow` mode, in Godot's interface: a node renamed, or cut and pasted
//! elsewhere, in a scene that others instance and inherit. Its script and the
//! changes those scenes make to it follow, open or closed, and come back.

use super::interface::Interface;
use super::shader_editor::run;
use crate::{Workbench, demo};
use gpui::{App, WeakEntity, Window};
use std::path::Path;

const STEPS: usize = 19;
const SCRIPT: &str = "follow/coin.gd";
/// Instances the coin, and is open in another tab.
const ROOM: &str = "follow/room.tscn";
/// Inherits the coin, and is closed.
const GOLD: &str = "follow/gold.tscn";

impl Interface<'_> {
    fn disk(&mut self, file: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(file)).unwrap())
    }

    fn has_lines(&mut self, file: &str, lines: &[&str]) {
        let text = self.disk(file);
        for line in lines {
            assert!(text.contains(line), "{line} is not in {file}\n{text}");
        }
    }

    fn choose_node(&mut self, path: &str) {
        self.with(|this| {
            this.script.editing = false;
            this.select(path, false);
        });
        let focus = self.with(|this| this.focus.clone());
        self.window.focus(&focus, self.cx);
        self.draw();
    }

    fn open_scene_tab(&mut self, file: &str) {
        self.with(|this| this.open_tab(Path::new(file)).unwrap());
    }

    fn live(&mut self, path: &str) -> bool {
        self.with(|this| this.nodes.iter().any(|node| node.path == path))
    }

    fn follow(&mut self, step: usize) -> bool {
        if self.with(|this| this.following_rename()) {
            return false;
        }
        match step {
            0 => self.open_scene_tab(ROOM),
            1 => {
                assert!(self.live("Coin/Body/Flag"), "{}", self.with(|this| this.status.clone()));
                demo::clip("follow");
                self.picture();
                self.open_scene_tab("follow/coin.tscn");
            }
            2 => {
                self.choose_node("Body");
                self.picture();
                // The key of Godot in each system.
                self.key(if crate::keys::MAC { "enter" } else { "f2" });
                self.with(|this| assert!(this.rename_input.is_some(), "{}", this.status));
                self.key("cmd-a");
                self.key("backspace");
                super::script::type_text("Corps", self.window, self.cx);
                self.key("enter");
            }
            3 => {
                self.with(|this| assert!(this.status.contains("1 chemin a suivi dans 1 script"), "{}", this.status));
                self.has_lines(ROOM, &["parent=\"Coin/Body\""]);
                self.has_lines(SCRIPT, &["$Body/Lamp"]);
                self.picture();
                self.key("cmd-s");
            }
            4 => {
                self.with(|this| assert!(this.status.contains("2 autres scènes ont suivi"), "{}", this.status));
                self.has_lines(SCRIPT, &["$Corps/Lamp"]);
                self.has_lines(ROOM, &["[node name=\"Corps\" parent=\"Coin\" index=\"0\"]", "parent=\"Coin/Corps\"", "target = NodePath(\"Coin/Corps/Lamp\")", "from=\"Coin/Corps/Lamp\""]);
                self.has_lines(GOLD, &["[node name=\"Lamp\" parent=\"Corps\" index=\"0\"]"]);
                self.with(|this| assert!(!this.any_dirty(), "the open scene follows as saved"));
                self.open_scene_tab(ROOM);
            }
            5 => {
                assert!(self.live("Coin/Corps/Flag") && !self.live("Coin/Body"), "Godot finds the node the other scene adds under it");
                self.with(|this| this.select("Coin/Corps/Flag", false));
                self.picture();
                println!("FOLLOW RENAME PASS the scenes that change the node, open or not, follow at the save");
                self.open_scene_tab("follow/coin.tscn");
            }
            6 => self.key("cmd-z"),
            7 => self.key("cmd-s"),
            8 => {
                self.has_lines(ROOM, &["parent=\"Coin/Body\"", "target = NodePath(\"Coin/Body/Lamp\")"]);
                self.has_lines(GOLD, &["parent=\"Body\""]);
                self.has_lines(SCRIPT, &["$Body/Lamp"]);
                println!("FOLLOW BACK PASS undone and saved, every file is as before");
                self.choose_node("Body/Lamp");
            }
            9 => {
                if self.chosen() != ["Body/Lamp"] {
                    return false;
                }
                self.key("cmd-x");
            }
            10 => {
                assert!(!self.live("Body/Lamp"), "{}", self.with(|this| this.status.clone()));
                self.has_lines(SCRIPT, &["$Body/Lamp"]);
                self.choose_node("Group");
            }
            11 => {
                if self.chosen() != ["Group"] {
                    return false;
                }
                self.key("cmd-v");
            }
            12 => {
                assert!(self.live("Group/Lamp"), "{} {:?}", self.with(|this| this.status.clone()), self.with(|this| this.live_paths()));
                self.with(|this| assert!(this.status.contains("Nœud collé. 1 chemin a suivi dans 1 script"), "{}", this.status));
                self.picture();
                // Again: a copy, that nothing follows.
                self.choose_node("Group");
            }
            13 => {
                if self.chosen() != ["Group"] {
                    return false;
                }
                self.key("cmd-v");
            }
            14 => {
                assert!(self.live("Group/Lamp2"));
                self.with(|this| assert!(!this.status.contains("suivi"), "{}", this.status));
                self.key("cmd-z");
            }
            15 => self.key("cmd-s"),
            16 => {
                self.has_lines(SCRIPT, &["$Group/Lamp"]);
                self.has_lines(ROOM, &["target = NodePath(\"Coin/Group/Lamp\")", "from=\"Coin/Group/Lamp\""]);
                self.has_lines(GOLD, &["[node name=\"Lamp\" parent=\"Group\" index=\"0\"]"]);
                self.picture();
                println!("FOLLOW CUT PASS a node cut and pasted elsewhere is followed as a dragged one, and its copy is not");
                self.key("cmd-z");
            }
            17 => self.key("cmd-z"),
            18 => {
                assert!(self.live("Body/Lamp"));
                self.key("cmd-s");
                demo::clip_end();
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "FOLLOW", STEPS, |test, step| test.follow(step));
}
