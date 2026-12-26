//! The `external` mode: the test writes in the project as Git or an agent would,
//! then the window looks at the disk as when it comes back to the front. The
//! dialog is answered with real clicks.

use super::materials::Test;
use crate::commands::Command;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const COPY: &str = "ExtraFloor1Copy";
const STAGE: &str = "stage/stage.tscn";

impl Test<'_> {
    fn disk(&mut self, file: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(file)).unwrap())
    }

    fn write_disk(&mut self, file: &str, change: impl FnOnce(String) -> String) {
        let text = change(self.disk(file));
        self.with(|this| std::fs::write(this.files.root().join(file), text).unwrap());
    }

    fn add_node(&mut self, file: &str, name: &str) {
        self.write_disk(file, |text| format!("{}\n\n[node name=\"{name}\" type=\"Node3D\" parent=\".\"]\n", text.trim_end()));
    }

    fn come_back(&mut self) {
        let window = &mut *self.window;
        self.entity.update(self.cx, |this, cx| this.window_returned(window, cx)).unwrap();
    }

    /// The files the open dialog names, and whether each has edits.
    fn asked(&mut self) -> Vec<(String, bool)> {
        self.with(|this| {
            let asked = this.external.asked.as_ref().unwrap_or_else(|| panic!("no dialog: {}", this.status));
            asked.iter().map(|file| (file.file.clone(), file.edited)).collect()
        })
    }

    fn type_in_script(&mut self, end: &str) {
        self.with(|this| {
            let open = this.script.open.as_mut().unwrap();
            let text = open.buffer.text() + end;
            assert!(open.buffer.replace_all(&text));
        });
    }

    fn external_step(&mut self, step: usize) {
        match step {
            0 => self.with(|this| this.open_tab(Path::new("coin/coin.tscn")).unwrap()),
            1 => self.with(|this| this.select("Circle", false)),
            2 => self.menu(Command::Duplicate),
            3 => {
                assert_eq!(self.copied("CircleCopy"), [true; 2]);
                self.with(|this| this.open_tab(Path::new("game.tscn")).unwrap());
                self.entity
                    .update(self.cx, |this, cx| {
                        let path = this.files.root().join("coin/coin.gd");
                        this.open_script(&path, cx);
                    })
                    .unwrap();
            }
            4 => {
                // Nothing here needs a choice.
                self.with(|this| assert_eq!(this.nodes.iter().find(|node| node.name == "Enemy1").unwrap().class, "RigidBody3D"));
                self.write_disk("enemy/enemy.tscn", |text| text.replacen("type=\"RigidBody3D\"", "type=\"VehicleBody3D\"", 1));
                self.write_disk("coin/coin.gd", |text| text + "\n# Dehors\n");
                self.with(|this| {
                    let root = this.files.root();
                    std::fs::create_dir(root.join("neuf")).unwrap();
                    std::fs::copy(root.join("stage/tiles_albedo.webp"), root.join("neuf/image.webp")).unwrap();
                    std::fs::remove_file(root.join("README.md")).unwrap();
                });
                self.come_back();
            }
            5 => {
                self.with(|this| {
                    assert!(this.external.asked.is_none());
                    assert_eq!(this.nodes.iter().find(|node| node.name == "Enemy1").unwrap().class, "VehicleBody3D", "{}", this.status);
                    assert!(this.script.open.as_ref().unwrap().buffer.text().ends_with("\n# Dehors\n"));
                    assert!(this.preview.join("neuf/image.webp.import").exists() && !this.preview.join("README.md").exists());
                    assert!(this.files.entry_names().contains(&"neuf".to_owned()));
                });
                assert!(self.disk("neuf/image.webp.import").contains("importer=\"texture\""));
                println!("EXTERNAL FOLLOW PASS an instanced scene, a script and a new picture, without a question");
                self.with(|this| this.switch_tab(0).unwrap());
            }
            6 => self.with(|this| this.select("ExtraFloor1", false)),
            7 => self.menu(Command::Duplicate),
            8 => {
                assert_eq!(self.copied(COPY), [true; 2]);
                self.type_in_script("# Ici\n");
                self.add_node(STAGE, "Dehors");
                self.add_node("game.tscn", "Dehors");
                self.write_disk("coin/coin.gd", |text| text + "# Encore\n");
                self.come_back();
            }
            9 => {
                let expected = [(STAGE, true), ("game.tscn", false), ("coin/coin.gd", true)].map(|(file, edited)| (file.to_owned(), edited));
                assert_eq!(self.asked(), expected);
                // The dialog is modal.
                self.menu(Command::Undo);
            }
            10 => {
                assert_eq!(self.copied(COPY), [true; 2]);
                test_key("escape", self.window, self.cx);
            }
            11 => {
                self.with(|this| assert!(this.external.asked.is_none() && this.document.dirty() && this.script_dirty()));
                assert!(self.disk(STAGE).contains("Dehors"));
                println!("EXTERNAL CANCEL PASS nothing is written nor lost");
                // A save would write over the disk: it asks first.
                self.menu(Command::Save);
            }
            12 => {
                assert_eq!(self.asked().len(), 3);
                self.banner("external-keep");
            }
            13 => {
                let (stage, script) = (self.disk(STAGE), self.disk("coin/coin.gd"));
                assert!(stage.contains(COPY) && !stage.contains("Dehors"));
                assert!(script.ends_with("# Dehors\n# Ici\n") && !self.disk("game.tscn").contains("Dehors"));
                self.with(|this| assert!(!this.document.dirty() && !this.script_dirty() && this.newer_files().is_empty(), "{}", this.status));
                println!("EXTERNAL KEEP PASS the versions open here are written");
                self.with(|this| this.select("ExtraFloor2", false));
            }
            14 => self.menu(Command::Duplicate),
            15 => {
                self.with(|this| assert!(this.document.dirty()));
                self.type_in_script("# Perdu\n");
                self.add_node(STAGE, "Dehors");
                self.add_node("game.tscn", "Dehors");
                self.write_disk("coin/coin.gd", |text| text + "# Encore\n");
                self.come_back();
            }
            16 => self.banner("external-reload"),
            17 => {
                assert_eq!(self.copied("Dehors"), [true; 2]);
                assert_eq!(self.copied("ExtraFloor2Copy"), [false; 2]);
                self.with(|this| {
                    assert!(!this.document.dirty() && !this.document.can_undo(), "{}", this.status);
                    assert!(this.script.open.as_ref().unwrap().buffer.text().ends_with("# Ici\n# Encore\n") && !this.script_dirty());
                    this.switch_tab(1).unwrap();
                });
            }
            18 => {
                assert_eq!(self.copied("CircleCopy"), [true; 2]);
                self.with(|this| assert!(this.document.dirty() && this.document.can_undo(), "the file nobody else changed keeps its edits"));
                self.with(|this| this.switch_tab(2).unwrap());
            }
            19 => {
                assert_eq!(self.copied("Dehors"), [true; 2]);
                println!("EXTERNAL RELOAD PASS the disk's versions, and the other edits stay");
                self.with(|this| this.switch_tab(0).unwrap());
            }
            20 => {
                self.entity.update(self.cx, |this, cx| this.reveal_panel(crate::layout::Panel::Viewport, cx)).unwrap();
                self.write_disk(STAGE, |text| format!("<<<<<<< HEAD\n{text}"));
                self.come_back();
            }
            21 => {
                for _ in 0..2 {
                    self.window.draw(self.cx).clear(self.cx);
                }
                self.with(|this| assert!(this.view.size.width > gpui::px(0.) && crate::system::is_dimmed(&this.layer), "the dialog shows over the 3D view"));
                self.banner("external-reload");
                // The view is whole again with the next frame.
                self.window.draw(self.cx).clear(self.cx);
                self.with(|this| assert!(!crate::system::is_dimmed(&this.layer)));
            }
            22 => {
                self.with(|this| assert!(this.status.contains("n’a pas été rechargée"), "{}", this.status));
                assert_eq!(self.copied("Dehors"), [true; 2]);
                self.write_disk(STAGE, |text| text.replacen("<<<<<<< HEAD\n", "", 1));
                self.come_back();
            }
            23 => {
                self.with(|this| assert!(this.external.asked.is_none() && !this.document.dirty()));
                println!("EXTERNAL BROKEN PASS a scene with a Git conflict is not opened, and the open one stays");
                self.with(|this| this.switch_tab(1).unwrap());
            }
            24 => self.menu(Command::Save),
            25 => {
                self.with(|this| {
                    this.switch_tab(2).unwrap();
                    std::fs::remove_file(this.files.root().join("game.tscn")).unwrap();
                });
                self.come_back();
            }
            26 => {
                self.with(|this| assert!(this.external.asked.is_none() && this.scene == "game.tscn" && this.document.gone()));
                self.menu(Command::Save);
            }
            27 => {
                assert!(self.disk("game.tscn").contains("Dehors"));
                self.with(|this| {
                    assert!(this.status.contains("recréée") && this.preview.join("game.tscn").exists(), "{}", this.status);
                    assert!(this.files.entry_names().contains(&"game.tscn".to_owned()) || !this.files.directory.as_os_str().is_empty());
                });
                println!("EXTERNAL DELETED PASS a scene deleted from the disk is saved again");
            }
            _ => unreachable!(),
        }
    }
}

const STEPS: usize = 28;

/// The node that the step before selected. Godot has to confirm it first: a
/// command sent earlier acts on the node selected before (docs/limites.md).
fn selected_for(step: usize) -> Option<&'static str> {
    match step {
        2 => Some("Circle"),
        7 => Some("ExtraFloor1"),
        14 => Some("ExtraFloor2"),
        _ => None,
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
                            assert!(start.elapsed() < crate::verify::patience(80), "external step {step}: {}", this.status);
                            let unconfirmed = selected_for(step).is_some_and(|node| *this.selected_paths != [node]);
                            unconfirmed || this.busy() || this.properties.pending.is_some() || this.external.running() && this.external.asked.is_none()
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    if step < STEPS {
                        (Test { entity: &entity, window, cx }).external_step(step);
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
