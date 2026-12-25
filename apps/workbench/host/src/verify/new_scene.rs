//! The `new-scene` mode: ⌘N shows an empty scene, its root comes from the tree
//! or from the dialog of all classes, ⌘A adds any node with that dialog, undo
//! goes back to nothing, and the file has a name only once it is saved.

use super::interface::Interface;
use crate::commands::{Command, ProfileId};
use crate::layout::Panel;
use crate::{Workbench, demo};
use gpui::{App, WeakEntity, Window};
use std::path::Path;

const STEPS: usize = 16;
const FILE: &str = "workbench_new.tscn";

impl Interface<'_> {
    fn paths(&mut self) -> Vec<String> {
        self.with(|this| this.live_paths())
    }

    fn look_up(&mut self, text: &str) {
        crate::test_text(text, self.window, self.cx);
        self.draw();
    }

    fn still(&mut self, file: &'static str) {
        self.draw();
        demo::frame(self.window, 1500, None);
        demo::save_last(file);
    }

    fn new_scene(&mut self, step: usize) -> bool {
        match step {
            0 => {
                // The project's singletons have their names in the preview, and do not run.
                self.with(|this| assert!(this.output.stream.diagnostics() == 0 && !this.output.stream.contains("Score"), "{:?}", this.output.stream.snapshot(true).iter().map(|line| line.text.clone()).collect::<Vec<_>>()));
                println!("NEW SCENE SINGLETON PASS a script that names a singleton compiles");
                self.command(Command::Profile(ProfileId::Godot));
                self.shows(&[Panel::Scene, Panel::Viewport]);
                self.key("cmd-n");
            }
            1 => {
                self.with(|this| assert!(this.document.is_empty() && !this.document.dirty() && this.nodes.is_empty() && this.tabs.entries.len() == 2));
                self.at("root:other");
                self.still("new-scene.png");
                // The same empty tab, not a second one.
                self.key("cmd-n");
                self.with(|this| assert_eq!(this.tabs.entries.len(), 2));
                println!("NEW SCENE EMPTY PASS an empty scene in a tab, without any file");
                self.press("root:Space");
            }
            2 => {
                assert_eq!(self.paths(), ["."]);
                self.with(|this| assert!(this.document.dirty() && this.nodes[0].class == "Node3D"));
                println!("NEW SCENE ROOT PASS one click gives it a 3D root");
                self.key("cmd-a");
            }
            // The preview answers a little later.
            3 if self.with(|this| !this.node_classes.known()) => return false,
            3 => {
                self.look_up("characterb");
                self.with(|this| assert_eq!(this.create_chosen(), "CharacterBody2D"));
                self.key("down");
                self.look_up("ody3");
                self.with(|this| assert_eq!(this.create_chosen(), "CharacterBody3D"));
                assert_eq!(self.with(|this| this.create_rows()), ["Node", "Node3D", "CollisionObject3D", "PhysicsBody3D", "CharacterBody3D"]);
                self.press("create:favorite");
            }
            4 => {
                // The icons are read between two steps.
                self.still("create-node.png");
                self.with(|this| assert_eq!(this.layout.favorite_nodes(), ["CharacterBody3D"]));
                println!("NEW SCENE DIALOG PASS a search, a favorite and what the class is for");
                self.key("enter");
                self.with(|this| assert!(this.node_classes.dialog.is_none(), "{}", this.status));
            }
            5 => {
                assert_eq!(self.paths(), [".", "CharacterBody3D"]);
                self.key("cmd-a");
                self.look_up("cshape3");
                self.with(|this| assert_eq!(this.create_chosen(), "CollisionShape3D"));
                self.press("create:create");
            }
            6 => {
                assert_eq!(self.paths(), [".", "CharacterBody3D", "CharacterBody3D/CollisionShape3D"], "under the selected node");
                println!("NEW SCENE CHILD PASS a node of any class, under the selected one");
                self.key("cmd-a");
                self.look_up("bullet");
                self.with(|this| assert_eq!(this.create_chosen(), "Bullet"));
                self.key("enter");
            }
            7 => {
                let path = self.paths().into_iter().find(|path| path.ends_with("/Bullet")).expect("the project's class");
                self.with(|this| assert!(this.document.node_script(&path).is_some()));
                self.holds("path=\"res://player/bullet/bullet.gd\"");
                println!("NEW SCENE PROJECT PASS a class of the project comes with its script");
                self.key("cmd-z");
            }
            8 | 9 => self.key("cmd-z"),
            10 => {
                self.with(|this| assert!(!this.document.is_empty()));
                self.key("cmd-z");
            }
            11 => {
                self.with(|this| assert!(this.document.is_empty() && !this.document.dirty()));
                // Saving nothing says why.
                self.key("cmd-s");
                self.with(|this| assert!(this.status.contains("nœud racine")));
                println!("NEW SCENE UNDO PASS back to the empty scene");
                self.press("root:other");
                self.look_up("vboxcontainer");
                self.key("enter");
            }
            12 => {
                self.with(|this| assert!(this.canvas_scene() && this.nodes[0].class == "VBoxContainer"));
                println!("NEW SCENE OTHER PASS any 2D, 3D or interface node can be the root");
                self.with(|this| this.save_as(Path::new(FILE))).unwrap();
            }
            13 => {
                self.with(|this| {
                    let file = this.files.root().join(FILE);
                    assert!(std::fs::read_to_string(&file).unwrap().contains("type=\"VBoxContainer\""));
                    assert!(this.scene == FILE && !this.document.dirty() && !this.document.unwritten());
                    std::fs::remove_file(file).unwrap();
                });
                println!("NEW SCENE SAVE PASS the scene has its file");
                self.command(Command::CloseScene);
            }
            14 => {
                // The last scene leaves an empty one, as in Godot.
                self.with(|this| assert_eq!((this.tabs.entries.len(), this.scene.as_str()), (1, "stage/stage.tscn")));
                self.command(Command::CloseScene);
            }
            _ => {
                self.with(|this| assert!(this.tabs.entries.len() == 1 && this.document.is_empty()));
                println!("NEW SCENE CLOSE PASS the last scene leaves an empty one");
                self.command(Command::Profile(ProfileId::Workbench));
                self.command(Command::LeftPanels);
                self.at("root:Plane");
                self.still("new-scene-workbench.png");
                self.command(Command::CreateNode);
                self.with(|this| assert!(this.node_classes.dialog.is_some()));
                self.press("create:cancel");
                self.with(|this| assert!(this.node_classes.dialog.is_none()));
                println!("NEW SCENE WORKBENCH PASS the same in the other interfaces");
            }
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    super::shader_editor::run(entity, window, cx, "NEW SCENE", STEPS, |test, step| test.new_scene(step));
}
