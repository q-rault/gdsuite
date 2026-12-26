//! The `model` mode, with real clicks in Import: the parts of a 3D model get
//! their own settings, undone and redone in the part they change, then a new
//! import brings the files it wrote to the project. An independent Godot then
//! imports the project and loads the model.

use super::materials::Test;
use crate::commands::Command;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const MODEL: &str = "enemy/enemy.glb";
const BODY: &str = "nodes/PATH:Skeleton/Skeleton3D/Body";
const MESH: &str = "meshes/enemy_body";
const RED: &str = "materials/enemy_red";
const STEPS: usize = 31;

impl Test<'_> {
    /// From the settings of a part to those of another, through the list.
    fn part(&mut self, key: &str) {
        if self.with(|this| !this.imports.part.is_empty()) {
            self.hit("import:content");
        }
        self.with(|this| this.scroll_to_part(key));
        self.hit(&format!("part:{key}"));
        self.with(|this| assert_eq!(this.imports.part, key));
    }

    fn part_fill(&mut self, option: &str, text: &str) {
        self.with(|this| this.scroll_to_import(option));
        self.fill(&format!("prop:import:{option}"), text);
    }

    fn model_step(&mut self, step: usize) {
        match step {
            0 => {
                self.with(|this| this.files.show("enemy".into()));
                self.choose_file("enemy.glb", Command::ImportSettings);
            }
            1 => {
                self.with(|this| assert!(this.find_property("import:nodes/root_scale").is_some(), "the settings of the whole model come first"));
                self.hit("import:content");
            }
            2 => {
                let keys = self.with(|this| this.imports.parts.iter().map(|part| part.key.clone()).collect::<Vec<_>>());
                let expected = [
                    "nodes/PATH:Skeleton",
                    "nodes/PATH:Skeleton/Skeleton3D",
                    BODY,
                    MESH,
                    RED,
                    "materials/enemy_black",
                    "materials/enemy_glow",
                    "nodes/PATH:AnimationPlayer",
                    "animations/RESET",
                    "animations/idle",
                    "animations/impact",
                    "animations/walk",
                ];
                assert_eq!(keys, expected);
                self.part(BODY);
            }
            3 => {
                assert_eq!(self.import_shown("physics/shape_type"), None, "it has no effect yet");
                self.import_row("generate/physics", "prop:*");
            }
            4 => {
                assert_eq!(self.import_shown("physics/shape_type").as_deref(), Some("Automatic"));
                self.import_row("physics/shape_type", "prop:*");
                self.import_row("physics/shape_type", "option:*:3");
            }
            5 => {
                assert_eq!(self.import_shown("primitive/size").as_deref(), Some("2 ; 2 ; 2"), "a box has a size");
                assert_eq!(self.import_shown("primitive/radius"), None);
                self.part("nodes/PATH:Skeleton/Skeleton3D");
            }
            6 => {
                assert_eq!(self.import_shown("retarget/rest_fixer/retarget_method"), None, "it needs a BoneMap");
                self.part_fill("retarget/bone_map", "res://coin/coin_material.tres");
            }
            7 => {
                self.with(|this| assert!(this.status.contains("n’est pas de ce type : BoneMap"), "{}", this.status));
                self.part(MESH);
            }
            8 => {
                self.import_row("generate/lods", "prop:*");
                self.import_row("generate/lods", "option:*:2");
            }
            9 => self.import_row("save_to_file/enabled", "prop:*"),
            10 => self.part_fill("save_to_file/path", "res://coin/coin_material.tres"),
            11 => {
                self.with(|this| assert!(this.status.contains("existe déjà"), "{}", this.status));
                self.part_fill("save_to_file/path", "res://enemy/corps.res");
            }
            12 => {
                assert_eq!(self.import_shown("save_to_file/path").as_deref(), Some("res://enemy/corps.res"));
                println!("MODEL PARTS PASS the collision of a node and the file of a mesh");
                self.part(RED);
            }
            13 => self.import_row("use_external/enabled", "prop:*"),
            14 => self.part_fill("use_external/path", "res://coin/coin_material.tres"),
            15 => {
                assert_eq!(self.import_shown("use_external/path").as_deref(), Some("res://coin/coin_material.tres"));
                self.part("animations/walk");
            }
            16 => {
                self.import_row("settings/loop_mode", "prop:*");
                self.import_row("settings/loop_mode", "option:*:2");
            }
            // Undo goes back to the part each edit changed.
            17 | 18 => test_key("cmd-z", self.window, self.cx),
            19 => {
                self.with(|this| assert_eq!(this.imports.part, RED));
                assert_eq!(self.import_shown("use_external/path").as_deref(), Some(""));
                test_key("cmd-shift-z", self.window, self.cx);
            }
            20 => test_key("cmd-shift-z", self.window, self.cx),
            21 => {
                self.with(|this| assert_eq!(this.imports.part, "animations/walk"));
                assert_eq!(self.import_shown("settings/loop_mode").as_deref(), Some("Pingpong"));
                self.part("animations/impact");
            }
            22 => self.part_fill("slices/amount", "1"),
            23 => self.part_fill("slice_1/name", "choc"),
            24 => self.part_fill("slice_1/end_frame", "5"),
            25 => self.part("nodes/PATH:AnimationPlayer"),
            26 => {
                assert_eq!(self.import_shown("optimizer/max_velocity_error").as_deref(), Some("0.01"));
                self.import_row("optimizer/enabled", "prop:*");
            }
            27 => {
                assert_eq!(self.import_shown("optimizer/max_velocity_error"), None);
                let file = self.with(|this| std::fs::read_to_string(this.files.root().join("enemy/enemy.glb.import")).unwrap());
                assert!(file.contains("\n_subresources={}\n"), "nothing is written before Réimporter");
                println!("MODEL HISTORY PASS each edit undone and redone in its part");
                self.reimport_file();
            }
            28 => {
                self.import_done(MODEL, &["\"generate/physics\": true,", "\"slice_1/name\": \"choc\",", "\"optimizer/enabled\": false"]);
                self.with(|this| {
                    assert!(this.files.root().join("enemy/corps.res").is_file(), "the mesh file is in the project");
                    assert!(this.files.entry_names().iter().any(|name| name == "corps.res"), "Fichiers lists it");
                });
                self.hit("import:content");
            }
            29 => self.hit("import:animations"),
            30 => {
                self.with(|this| assert_eq!(this.imports.part, "", "{}", this.status));
                self.reimport_file();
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
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "model step {step}: {}", this.status);
                            this.busy()
                                || this.properties.pending.is_some()
                                || this.properties.pending_edit.is_some()
                                || this.imports.waiting()
                                || (step > 0 && this.selected_file().is_some_and(|file| this.imports.file.as_ref() != Some(&file)))
                                || this.imports.importing()
                        })
                        .unwrap();
                    if !waiting {
                        let mut test = Test { entity: &entity, window, cx };
                        if step < STEPS {
                            test.model_step(step);
                        } else {
                            test.import_done(MODEL, &[]);
                            test.with(|this| {
                                for name in ["RESET", "idle", "impact", "walk"] {
                                    assert!(this.files.root().join(format!("enemy/{name}.res")).is_file(), "{name}.res is in the project");
                                }
                                assert!(!this.document.dirty());
                            });
                            println!("MODEL FILES PASS what Godot wrote is in the project");
                        }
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
