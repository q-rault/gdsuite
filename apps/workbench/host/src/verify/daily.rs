//! The `daily` mode: nodes copied from a scene to another, cut, pasted and
//! ordered, two scenes saved at once, one saved in another file, then files
//! opened by their name. An independent Godot then opens the scenes.

use super::materials::Test;
use crate::commands::Command;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const NODE: &str = "ExtraFloor1";
const COIN: &str = "coin/coin.tscn";
const STAGE: &str = "stage/stage.tscn";
const COPY: &str = "stage/copie.tscn";
const STEPS: usize = 22;

impl Test<'_> {
    /// The children of the root, as Godot has them.
    fn siblings(&mut self) -> Vec<String> {
        self.with(|this| this.nodes.iter().filter(|node| node.path != "." && !node.path.contains('/')).map(|node| node.name.clone()).collect())
    }

    fn quick_open(&mut self, command: Command, name: &str) {
        let window = &mut *self.window;
        self.entity.update(self.cx, |this, cx| this.open_quick(command, window, cx)).unwrap();
        self.window.draw(self.cx).clear(self.cx);
        super::script::type_text(name, self.window, self.cx);
        self.show_result();
        test_key("enter", self.window, self.cx);
    }

    fn disk_text(&mut self, file: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(file)).unwrap())
    }

    fn daily_step(&mut self, step: usize) {
        match step {
            0 => {
                self.with(|this| {
                    this.paste_nodes(false);
                    assert!(this.status.contains("Copiez d’abord"), "{}", this.status);
                    this.copy_nodes();
                    assert_eq!(this.status, "Nœud copié.");
                    this.open_tab(Path::new(COIN)).unwrap();
                });
            }
            1 => self.menu(Command::PasteNodes),
            2 => {
                assert_eq!(self.copied(NODE), [true; 2]);
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), [NODE], "{}", this.status));
                self.menu(Command::Undo);
            }
            3 => {
                assert_eq!(self.copied(NODE), [false; 2]);
                self.with(|this| assert!(!this.document.dirty(), "the files it uses go too"));
                self.menu(Command::Redo);
            }
            4 => {
                assert_eq!(self.siblings().last().unwrap(), NODE);
                println!("DAILY PASTE PASS a node with its mesh, in another scene");
                self.menu(Command::MoveNodeUp);
            }
            5 => {
                let siblings = self.siblings();
                assert_eq!(siblings.iter().position(|name| name == NODE), Some(siblings.len() - 2), "{siblings:?}");
                self.menu(Command::MoveNodeDown);
            }
            6 => {
                assert_eq!(self.siblings().last().unwrap(), NODE);
                self.with(|this| {
                    this.move_nodes(false);
                    assert!(this.status.contains("déjà le dernier"), "{}", this.status);
                });
                println!("DAILY ORDER PASS up, down, and no further");
                self.menu(Command::CutNodes);
            }
            7 => {
                assert_eq!(self.copied(NODE), [false; 2]);
                self.with(|this| this.select("Circle", false));
            }
            8 => self.menu(Command::PasteNodes),
            9 => {
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), [format!("Circle/{NODE}")], "{}", this.status));
                self.menu(Command::Undo);
            }
            10 => {
                self.with(|this| this.select("Circle", false));
            }
            11 => self.menu(Command::PasteBeside),
            12 => {
                self.with(|this| assert_eq!(this.selected_paths.as_slice(), [NODE], "{}", this.status));
                println!("DAILY CUT PASS cut, then pasted under a node and beside it");
                self.with(|this| this.switch_tab(0).unwrap());
            }
            13 => self.menu(Command::Duplicate),
            14 => {
                self.with(|this| assert!(this.tab_dirty(0) && this.tab_dirty(1)));
                self.menu(Command::SaveAll);
            }
            15 => {
                self.with(|this| assert!(!this.any_dirty() && this.status.starts_with("Toutes les scènes"), "{}", this.status));
                assert!(self.disk_text(COIN).contains(NODE) && self.disk_text(STAGE).contains("ExtraFloor1Copy"));
                println!("DAILY SAVE ALL PASS the scene shown and the other tab");
                self.with(|this| {
                    assert!(this.save_as(Path::new(COIN)).is_err(), "it is open in the other tab");
                    assert!(this.save_as(Path::new("stage/copie.txt")).is_err());
                    this.save_as(Path::new(COPY)).unwrap();
                });
            }
            16 => {
                assert_eq!(self.copied("ExtraFloor1Copy"), [true; 2]);
                self.with(|this| {
                    assert_eq!((this.scene.as_str(), this.document.dirty()), (COPY, false));
                    assert!(this.status.contains(COPY) && this.preview.join(COPY).exists(), "{}", this.status);
                });
                self.menu(Command::Undo);
            }
            17 => {
                assert_eq!(self.copied("ExtraFloor1Copy"), [false; 2]);
                self.menu(Command::Save);
            }
            18 => {
                assert!(!self.disk_text(COPY).contains("ExtraFloor1Copy") && self.disk_text(STAGE).contains("ExtraFloor1Copy"));
                println!("DAILY SAVE AS PASS the tab follows the new file, with its history");
                self.quick_open(Command::QuickOpenScene, "coin");
            }
            19 => {
                self.with(|this| assert_eq!(this.scene, COIN, "{}", this.status));
                self.quick_open(Command::QuickOpen, "follow gd");
            }
            20 => {
                self.with(|this| {
                    assert_eq!(this.script.open.as_ref().unwrap().resource, "res://player/follow_camera.gd");
                    this.script.editing = false;
                });
                self.quick_open(Command::QuickOpen, "tiles_albedo");
            }
            21 => {
                self.with(|this| assert_eq!(this.selected_file().as_deref(), Some(Path::new("stage/tiles_albedo.webp")), "{}", this.status));
                println!("DAILY OPEN PASS a scene, a script and a picture by their names");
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
            let mut step = 0;
            while step <= STEPS {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "daily step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some()
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    if step < STEPS {
                        (Test { entity: &entity, window, cx }).daily_step(step);
                        window.refresh();
                    }
                    step += 1;
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
