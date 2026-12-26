//! The `export` mode, with real clicks: the templates of Godot installed, a
//! preset added, set, undone, copied with its secrets and removed, then the
//! game exported, as a pack too, and an export that fails. A Godot of its own
//! then runs the game and saves the presets again.

use super::materials::Test;
use crate::commands::Command;
use crate::layout::Panel;
use crate::{TestInput, Workbench, run_test_input, test_key};
use gpui::{App, WeakEntity, Window};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SECRETS: &str = "[preset.0]\n\nscript_encryption_key=\"cle\"\n\n[preset.0.options]\n\n";

impl Test<'_> {
    fn presets_file(&mut self, name: &str) -> Option<String> {
        self.with(|this| std::fs::read_to_string(this.files.root().join(name)).ok())
    }

    fn presets(&mut self) -> String {
        self.presets_file("export_presets.cfg").unwrap()
    }

    /// The row of a setting at the top of the panel, then a click on one of its controls.
    fn export_row(&mut self, name: &str, control: &str) {
        self.with(|this| this.scroll_to_export(name));
        self.hit(&control.replace('*', &format!("export:{name}")));
    }

    fn export_fill(&mut self, name: &str, text: &str) {
        self.with(|this| this.scroll_to_export(name));
        self.fill(&format!("prop:export:{name}"), text);
    }

    fn has(&mut self, line: &str) {
        let (file, status) = (self.presets(), self.with(|this| this.status.clone()));
        assert!(file.contains(line), "{line} is missing ({status}): {file}");
    }

    fn shows_status(&mut self, words: &str) {
        self.with(|this| {
            let output: Vec<_> = this.output.stream.snapshot(true).iter().map(|line| line.text.clone()).collect();
            assert!(this.status.contains(words), "{words}: {}\n{}", this.status, output.join("\n"));
        });
    }

    fn templates(&mut self, file: &str) {
        let file = PathBuf::from(std::env::var("WORKBENCH_EXPORT_FILES").unwrap()).join(file);
        let entity = self.entity.clone();
        entity.update(self.cx, |this, cx| this.install_templates(&file, cx)).unwrap().unwrap();
    }

    fn export_step(&mut self, step: usize, before: &mut String) {
        match step {
            0 => run_test_input(TestInput::Menu(Command::ExportProject), self.window, self.cx),
            1 => {
                self.with(|this| {
                    assert!(this.panel_shown(Panel::Export) && !this.panel_shown(Panel::Viewport), "in place of the 3D view");
                    assert!(this.exports.presets.is_empty());
                });
                self.hit("export:add");
                self.hit("export:add:Linux");
            }
            2 => {
                let file = self.presets();
                assert!(file.starts_with("[runnable_presets]\n\nLinux=\"Linux\"\n\n[preset.0]\n\nname=\"Linux\"\nplatform=\"Linux\"\n"), "{file}");
                self.with(|this| assert_eq!(this.exports.preset().unwrap().missing, ["release", "debug"]));
                self.hit("export:release");
                self.with(|this| assert!(!this.exports.working(), "no export without its template"));
                self.templates("autres.tpz");
            }
            3 => {
                self.shows_status("Ces modèles sont ceux de Godot 4.7.stable.");
                self.with(|this| assert_eq!(this.exports.preset().unwrap().missing.len(), 2));
                self.templates("modeles.tpz");
            }
            4 => {
                self.shows_status("Modèles d’export de Godot 4.8.stable installés.");
                self.with(|this| assert!(this.exports.preset().unwrap().missing.is_empty()));
                println!("EXPORT TEMPLATES PASS only those of this Godot are installed");
                *before = self.presets();
                self.export_fill("name", "Jeu Linux");
            }
            5 => {
                assert_eq!(self.presets(), before.replace("Linux=\"Linux\"", "Linux=\"Jeu Linux\"").replace("name=\"Linux\"", "name=\"Jeu Linux\""), "two lines change");
                self.hit("export:undo");
            }
            6 => {
                assert_eq!(&self.presets(), before, "undone");
                // The last click was in the panel: the shortcut is the panel's too.
                test_key("cmd-shift-z", self.window, self.cx);
            }
            7 => {
                self.has("name=\"Jeu Linux\"");
                self.export_fill("export_path", "../sortie/jeu.x86_64");
            }
            8 => {
                self.has("export_path=\"../sortie/jeu.x86_64\"");
                self.export_row("export_filter", "prop:*");
                self.export_row("export_filter", "option:*:1");
            }
            9 => {
                self.has("export_filter=\"scenes\"\nexport_files=PackedStringArray()\n");
                self.export_row("export_files", "res:*");
            }
            10 => self.export_fill("export_files›#size", "1"),
            11 => self.export_fill("export_files›0", "res://absente.tscn"),
            12 => {
                self.shows_status("n’est pas un fichier du projet");
                self.export_fill("export_files›0", "res://export/main.tscn");
            }
            13 => {
                self.has("export_files=PackedStringArray(\"res://export/main.tscn\")\n");
                self.fill("export:search", "ssh");
            }
            14 => {
                self.with(|this| assert!(this.find_property("export:options/ssh_remote_deploy/host").is_none(), "it has no effect yet"));
                self.hit("prop:export:options/ssh_remote_deploy/enabled");
            }
            15 => {
                self.has("ssh_remote_deploy/enabled=true\n");
                let host = self.with(|this| this.find_property("export:options/ssh_remote_deploy/host").map(|property| property.display()));
                assert_eq!(host.as_deref(), Some("user@host_ip"));
                self.hit("revert:export:options/ssh_remote_deploy/enabled");
            }
            16 => {
                self.has("ssh_remote_deploy/enabled=false\n");
                self.fill("export:search", "");
                println!("EXPORT SETTINGS PASS typed, chosen, listed, undone, redone and back to the default");
                // Godot keeps the secrets of a preset in another file, out of the shared ones.
                self.with(|this| {
                    let folder = this.files.root().join(".godot");
                    std::fs::create_dir_all(&folder).unwrap();
                    std::fs::write(folder.join("export_credentials.cfg"), SECRETS).unwrap();
                });
                *before = self.presets();
                self.hit("export:copy");
            }
            17 => {
                self.with(|this| {
                    assert_eq!((this.exports.presets.len(), this.exports.index), (2, 1));
                    assert!(this.exports.presets[0].runnable && !this.exports.presets[1].runnable);
                    assert_eq!(this.exports.presets[1].name, "Jeu Linux (copie)");
                });
                assert_eq!(self.presets_file(".godot/export_credentials.cfg").unwrap().matches("\"cle\"").count(), 2, "the copy has its secrets");
                self.hit("export:preset:0");
            }
            18 => self.hit("export:remove"),
            19 => {
                assert!(!self.presets().contains("preset.1") && !self.presets().contains("runnable_presets"), "the copy is the first preset");
                assert_eq!(self.presets_file(".godot/export_credentials.cfg").unwrap().matches("\"cle\"").count(), 1);
                self.hit("export:undo");
            }
            20 => self.hit("export:undo"),
            21 => {
                assert_eq!(&self.presets(), before);
                assert_eq!(self.presets_file(".godot/export_credentials.cfg").as_deref(), Some(SECRETS));
                self.hit("export:add");
                self.hit("export:add:Windows Desktop");
            }
            22 => {
                self.with(|this| assert_eq!((this.exports.presets.len(), this.exports.index), (2, 1)));
                self.has("\"Windows Desktop\"=\"Windows Desktop\"\n");
                println!("EXPORT PRESETS PASS added, copied and removed, and the secrets follow");
                self.hit("export:preset:0");
            }
            23 => self.hit("export:release"),
            24 => {
                self.shows_status("Jeu Linux exporté : jeu.x86_64");
                self.with(|this| assert!(this.exports.exported.as_ref().unwrap().ends_with("sortie/jeu.x86_64")));
                self.hit("export:pack");
            }
            25 => {
                self.shows_status("Jeu Linux exporté : jeu.pck (");
                self.with(|this| assert!(!this.document.dirty()));
                // Without a texture format, Godot refuses.
                self.fill("export:search", "texture");
                self.hit("prop:export:options/texture_format/s3tc_bptc");
            }
            26 => self.hit("export:debug"),
            27 => {
                self.shows_status("L’export de Jeu Linux a échoué.");
                self.with(|this| {
                    assert!(this.panel_shown(Panel::Output) && this.output.stream.contains("Cannot export project with preset"));
                    assert!(this.exports.exported.is_none());
                });
                self.hit("export:undo");
            }
            28 => {
                self.has("texture_format/s3tc_bptc=true\n");
                println!("EXPORT GAME PASS the game, its pack, and an export that fails");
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
            while step < 29 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(50), "export step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || (step > 0 && this.exports.waiting()) || this.exports.working()
                        })
                        .unwrap();
                    if !waiting {
                        (Test { entity: &entity, window, cx }).export_step(step, &mut before);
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
