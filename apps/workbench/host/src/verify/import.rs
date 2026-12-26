//! The `import` mode, with real clicks in Fichiers and Import: a texture, a
//! sound and a model set, undone and imported again, a broken picture that
//! leaves the project as it was, and a picture that Godot never saw. An
//! independent Godot then imports the project.

use super::materials::Test;
use crate::commands::Command;
use crate::layout::Panel;
use crate::{Workbench, previews, test_key};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const TILES: &str = "stage/tiles_albedo.webp";
const SOUND: &str = "coin/sound_coin.wav";
const MODEL: &str = "enemy/enemy.glb";

impl Test<'_> {
    fn import_file(&mut self, file: &str) -> Option<String> {
        self.with(|this| std::fs::read_to_string(this.files.root().join(format!("{file}.import"))).ok())
    }

    /// The row at the top of the panel, then a click on one of its controls.
    pub(super) fn import_row(&mut self, option: &str, control: &str) {
        self.with(|this| this.scroll_to_import(option));
        self.hit(&control.replace('*', &format!("import:{option}")));
    }

    /// Chooses a file of a folder in Fichiers, as a click on both would.
    fn open_import(&mut self, folder: &str, name: &str) {
        self.with(|this| this.files.show(folder.into()));
        self.press_file(name);
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
    }

    pub(super) fn import_shown(&mut self, option: &str) -> Option<String> {
        self.with(|this| this.find_property(&format!("import:{option}")).map(|property| property.display()))
    }

    pub(super) fn reimport_file(&mut self) {
        self.hit("import:reimport");
        self.with(|this| assert!(this.imports.importing(), "no import started: {}", this.status));
    }

    pub(super) fn import_done(&mut self, file: &str, lines: &[&str]) {
        let status = self.with(|this| this.status.clone());
        assert_eq!(status, format!("{file} réimporté."));
        let text = self.import_file(file).unwrap();
        for line in lines {
            assert!(text.contains(&format!("\n{line}\n")), "{line} is missing: {text}");
        }
    }

    fn import_step(&mut self, step: usize, before: &mut String) {
        match step {
            0 => {
                *before = self.import_file(TILES).unwrap();
                self.with(|this| this.files.show("stage".into()));
                self.choose_file("tiles_albedo.webp", Command::ImportSettings);
            }
            1 => {
                self.with(|this| assert!(this.panel_shown(Panel::Import) && !this.panel_shown(Panel::Scene), "a tab next to the scene tree"));
                assert_eq!(self.import_shown("compress/mode").as_deref(), Some("Lossless"));
                assert_eq!(self.import_shown("compress/high_quality"), None, "it has no effect yet");
                self.import_row("compress/mode", "prop:*");
                self.import_row("compress/mode", "option:*:2");
            }
            2 => {
                assert_eq!(self.import_shown("compress/high_quality").as_deref(), Some("Non"));
                self.with(|this| this.scroll_to_import("process/size_limit"));
                self.fill("prop:import:process/size_limit", "48");
            }
            3 => {
                assert_eq!(self.import_shown("process/size_limit").as_deref(), Some("48"));
                test_key("cmd-z", self.window, self.cx);
            }
            4 => {
                assert_eq!(self.import_shown("process/size_limit").as_deref(), Some("0"));
                self.with(|this| assert!(!this.document.dirty()));
                test_key("cmd-shift-z", self.window, self.cx);
            }
            5 => {
                assert_eq!(self.import_shown("process/size_limit").as_deref(), Some("48"));
                assert_eq!(self.import_file(TILES).as_deref(), Some(before.as_str()), "nothing is written before Réimporter");
                self.import_row("process/premult_alpha", "revert:*");
            }
            6 => {
                assert_eq!(self.import_shown("process/premult_alpha").as_deref(), Some("Non"));
                self.reimport_file();
            }
            7 => {
                self.import_done(TILES, &["compress/mode=2", "process/size_limit=48", "process/premult_alpha=false"]);
                self.with(|this| {
                    assert_eq!(this.selected_paths.as_slice(), ["ExtraFloor1"], "the selection stays");
                    assert!(!this.document.dirty());
                });
            }
            8 => {
                // The picture of the running Godot: the width in the header of its PNG.
                let key = previews::file_key(&format!("res://{TILES}"));
                let width = self.with(|this| this.previews.png(&key).map(|png| u32::from_be_bytes(png[16..20].try_into().unwrap())));
                assert_eq!(width, Some(48), "the running preview has the new texture");
                println!("IMPORT TEXTURE PASS chosen, typed, undone, redone, back to the default and imported");
                self.open_import("coin", "sound_coin.wav");
            }
            9 => {
                assert_eq!(self.import_shown("force/max_rate_hz"), None);
                self.import_row("force/mono", "prop:*");
            }
            10 => self.import_row("force/max_rate", "prop:*"),
            11 => {
                self.with(|this| this.scroll_to_import("force/max_rate_hz"));
                self.fill("prop:import:force/max_rate_hz", "22050");
            }
            // The edits of a file wait while another one shows.
            12 => self.open_import("enemy", "enemy.glb"),
            13 => {
                self.with(|this| this.scroll_to_import("nodes/root_scale"));
                self.fill("prop:import:nodes/root_scale", "2");
            }
            14 => self.reimport_file(),
            15 => {
                self.import_done(MODEL, &["nodes/root_scale=2.0"]);
                self.open_import("coin", "sound_coin.wav");
            }
            16 => {
                assert_eq!(self.import_shown("force/mono").as_deref(), Some("Oui"));
                self.reimport_file();
            }
            17 => {
                self.import_done(SOUND, &["force/mono=true", "force/max_rate=true", "force/max_rate_hz=22050.0"]);
                println!("IMPORT SOUND AND MODEL PASS each file keeps its own edits");
                self.open_import("import", "casse.png");
            }
            18 => self.hit("import:3d"),
            19 => {
                assert_eq!(self.import_shown("mipmaps/generate").as_deref(), Some("Oui"));
                self.reimport_file();
            }
            20 => {
                self.with(|this| assert!(this.status.contains("n’a pas pu importer import/casse.png"), "{}", this.status));
                assert_eq!(self.import_file("import/casse.png"), None);
                // A picture added while the editor runs.
                self.with(|this| {
                    let root = this.files.root();
                    std::fs::copy(root.join(TILES), root.join("import/nouveau.webp")).unwrap();
                    assert!(!this.preview.join("import/nouveau.webp").exists());
                });
                self.open_import("import", "nouveau.webp");
            }
            21 => {
                self.with(|this| assert!(this.imports.properties().next().is_none()));
                self.reimport_file();
            }
            22 => {
                self.import_done("import/nouveau.webp", &["importer=\"texture\"", "compress/mode=0"]);
                assert_eq!(self.import_shown("compress/mode").as_deref(), Some("Lossless"));
                self.open_import("stage", "stage.tscn");
            }
            23 => {
                self.with(|this| {
                    assert!(this.imports.properties().next().is_none() && !this.imports.waiting(), "a scene has no import settings");
                    assert!(this.preview.join(Path::new("import/nouveau.webp.import")).exists());
                });
                println!("IMPORT FILES PASS a broken picture changes nothing, and a new one is imported");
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
            while step < 24 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let key = previews::file_key(&format!("res://{TILES}"));
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "import step {step}: {}", this.status);
                            this.busy()
                                || this.properties.pending.is_some()
                                || this.properties.pending_edit.is_some()
                                || this.imports.waiting()
                                // The panel follows the chosen file at the next draw, once its last list came.
                                || (step > 0 && this.selected_file().is_some_and(|file| this.imports.file.as_ref() != Some(&file)))
                                || this.imports.importing()
                                || (step == 8 && !this.previews.is_fresh(&key))
                        })
                        .unwrap();
                    if !waiting {
                        (Test { entity: &entity, window, cx }).import_step(step, &mut before);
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
