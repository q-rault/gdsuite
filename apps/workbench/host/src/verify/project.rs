//! The `project` mode, with real clicks: settings searched, typed, chosen,
//! undone and put back to their default, an action of the game with its keys,
//! and two autoloads. A Godot of its own then reads `project.godot`.

use super::materials::Test;
use crate::layout::Panel;
use crate::project::Tab;
use crate::{TestInput, Workbench, commands::Command, run_test_input, test_key, test_text};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const GRAVITY: &str = "setting:physics/3d/default_gravity";
const MODE: &str = "setting:display/window/size/mode";
const MAIN_SCENE: &str = "setting:application/run/main_scene";
const MSAA: &str = "setting:rendering/anti_aliasing/quality/msaa_3d";

impl Test<'_> {
    pub(super) fn hit(&mut self, name: &str) {
        // Once to scroll to an open row, once to place its controls.
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
        // Godot's interface has the TileSet among the names under the view.
        let godot = match name {
            "tileset:open" => "bottom:TileSet",
            "sprites:open" => "bottom:SpriteFrames",
            _ => name,
        };
        if godot != name && self.with(|this| this.test.points.contains_key(godot)) {
            return super::interface::Interface { entity: self.entity, window: self.window, cx: self.cx }.press(godot);
        }
        let at = self.with(|this| *this.properties.verify_points.get(name).or_else(|| this.test.points.get(name)).unwrap_or_else(|| panic!("{name} was not drawn")));
        assert!(at.y < self.window.viewport_size().height, "{name} is under the window: {at:?}");
        // A point from an earlier list would click elsewhere.
        self.with(|this| this.properties.verify_points.clear());
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    pub(super) fn fill(&mut self, name: &str, text: &str) {
        self.hit(name);
        test_text(text, self.window, self.cx);
        test_key("enter", self.window, self.cx);
    }

    fn find(&mut self, words: &str) {
        self.fill("project:search", words);
    }

    fn file(&mut self) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join("project.godot")).unwrap())
    }

    fn wrote(&mut self, line: &str) {
        let (file, status) = (self.file(), self.with(|this| this.status.clone()));
        assert!(file.contains(line), "{line} is missing ({status}): {file}");
    }

    fn events(&mut self, action: &str) -> Vec<String> {
        self.with(|this| this.project.actions.iter().find(|row| row.name == action).unwrap_or_else(|| panic!("no action {action}")).events.clone())
    }

    fn project_step(&mut self, step: usize, before: &mut String) {
        match step {
            0 => {
                *before = self.file();
                run_test_input(TestInput::Menu(Command::TogglePanel(Panel::Project)), self.window, self.cx);
            }
            1 => {
                self.with(|this| assert!(this.panel_shown(Panel::Project) && !this.panel_shown(Panel::Viewport), "in place of the 3D view"));
                self.find("gravity 3d");
                self.fill(&format!("prop:{GRAVITY}"), "9,5");
            }
            2 => {
                assert_eq!(self.file(), before.replace("3d/default_gravity=22.0", "3d/default_gravity=9.5"), "one line changes");
                self.hit("project:undo");
            }
            3 => {
                assert_eq!(&self.file(), before, "undone");
                // The last click was in the panel: the shortcut is the panel's too.
                test_key("cmd-shift-z", self.window, self.cx);
            }
            4 => {
                self.wrote("3d/default_gravity=9.5");
                self.find("window size mode");
                self.hit(&format!("prop:{MODE}"));
                self.hit(&format!("option:{MODE}:3"));
            }
            5 => {
                self.wrote("[display]\n\nwindow/size/mode=3\nwindow/stretch/mode");
                self.find("msaa_3d");
                self.hit(&format!("revert:{MSAA}"));
            }
            6 => {
                assert!(!self.file().contains("msaa_3d"), "a default leaves the file");
                self.hit("project:category:application/run");
                self.fill(&format!("prop:{MAIN_SCENE}"), "game.tscn");
                self.with(|this| assert!(this.properties.pending_edit.is_some()));
            }
            7 => {
                self.with(|this| assert!(this.status.contains("res://game.tscn"), "a path of the project is asked: {}", this.status));
                self.fill(&format!("prop:{MAIN_SCENE}"), "res://stage/stage.tscn");
            }
            8 => {
                let shown = self.with(|this| this.find_property(MAIN_SCENE).unwrap().display());
                assert_eq!(shown, "res://stage/stage.tscn", "the path shows, whatever the file holds");
                println!("PROJECT SETTINGS PASS typed, undone, redone, chosen and back to the default");
                self.hit("project:actions");
                self.fill("project:new-action", "dash");
            }
            9 => {
                self.wrote("dash={\n\"deadzone\": 0.2,\n\"events\": []\n}\n");
                self.hit("project:add:dash");
                test_key("k", self.window, self.cx);
            }
            10 => {
                self.wrote("\"physical_keycode\": 75,");
                self.hit("project:add:dash");
                // F5 is the editor's own shortcut: here it goes to the game.
                test_key("f5", self.window, self.cx);
            }
            11 => {
                self.with(|this| assert!(!this.launching(), "F5 launches nothing"));
                self.hit("project:add:dash");
                self.hit("project:capture");
            }
            12 => {
                self.hit("project:add:dash");
                self.hit("project:inputs");
                self.hit("project:input:RT / R2");
            }
            13 => {
                let events = self.events("dash");
                let status = self.with(|this| this.status.clone());
                assert_eq!(events.len(), 4, "{events:?} {status}");
                assert_eq!(events[2..], ["Clic gauche", "Manette RT / R2"]);
                self.hit("project:event:dash:2");
            }
            14 => {
                assert_eq!(self.events("dash").len(), 3);
                self.fill("project:deadzone:dash", "0,5");
            }
            15 => self.fill("project:action:dash", "sprint"),
            16 => {
                self.wrote("sprint={\n\"deadzone\": 0.5,\n");
                assert_eq!(self.events("sprint").len(), 3);
                println!("PROJECT ACTIONS PASS an action, its keys, its dead zone and its name");
                self.hit("project:autoloads");
                self.fill("project:autoload-path", "res://project/game_state.gd");
            }
            17 => {
                self.wrote("[autoload]\n\nGameState=\"*res://project/game_state.gd\"\n\n[debug]");
                self.fill("project:autoload-name", "Node3D");
                self.fill("project:autoload-path", "res://project/hud.tscn");
            }
            18 => {
                self.with(|this| {
                    assert!(this.status.contains("Node3D"), "a class has this name: {}", this.status);
                    assert_eq!(this.project.autoloads.len(), 1);
                });
                self.fill("project:autoload-name", "Hud");
                self.fill("project:autoload-path", "res://project/hud.tscn");
            }
            19 => self.hit("project:up:Hud"),
            20 => {
                self.wrote("[autoload]\n\nHud=\"*res://project/hud.tscn\"\nGameState=\"*res://project/game_state.gd\"\n");
                self.hit("project:global:Hud");
            }
            21 => {
                self.wrote("Hud=\"res://project/hud.tscn\"");
                self.with(|this| {
                    assert!(this.project.tab == Tab::Autoloads && this.project.autoloads[0].path == "res://project/hud.tscn");
                    assert!(!this.document.dirty(), "the scene has no edit");
                });
                println!("PROJECT AUTOLOADS PASS added, refused, moved and out of the scripts");
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut before = String::new();
            let mut step = 0;
            while step < 22 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < Duration::from_secs(25), "project step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.project.waiting()
                        })
                        .unwrap();
                    if !waiting && (step != 1 || entity.update(cx, |this, _| this.project.properties().next().is_some()).unwrap()) {
                        (Test { entity: &entity, window, cx }).project_step(step, &mut before);
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
