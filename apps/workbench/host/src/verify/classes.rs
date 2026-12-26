//! The `classes` mode: global classes that appear, move and go while the editor
//! is open. The preview starts again to know them, and an unsaved node stays.
//! An independent Godot then makes its own list of the project's classes.

use super::materials::Test;
use crate::commands::Command;
use crate::file_actions::NewFile;
use crate::{Workbench, revival};
use gpui::{App, WeakEntity, Window};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const COPY: &str = "ExtraFloor1Copy";
const BASE: &str = "stage/plateforme.gd";
const STEPS: usize = 15;

impl Test<'_> {
    fn write_script_file(&mut self, file: &str, text: &str) {
        self.with(|this| std::fs::write(this.files.root().join(file), text).unwrap());
    }

    /// The window comes back to the front after another program worked.
    fn look_outside(&mut self) {
        let window = &mut *self.window;
        self.entity.update(self.cx, |this, cx| this.window_returned(window, cx)).unwrap();
    }

    /// The base and the script of a class the running preview knows.
    fn class(&mut self, name: &str) -> Option<(String, String)> {
        self.with(|this| this.classes.known.iter().find(|class| class.name == name).map(|class| (class.base.clone(), class.path.clone())))
    }

    /// The variables that Godot finds in the script of the node shown.
    fn exported(&mut self) -> Vec<String> {
        self.with(|this| {
            assert_eq!(this.properties.path.as_deref(), Some(COPY), "{}", this.status);
            let script = this.properties.groups.iter().filter(|group| group.script);
            script.flat_map(|group| group.properties.iter().map(|property| property.name.clone())).collect()
        })
    }

    /// The preview is back, with the node that was never saved.
    fn assert_kept(&mut self, status: &str) {
        assert_eq!(self.copied(COPY), [true; 2]);
        self.with(|this| {
            assert!(this.status.contains(status), "{}", this.status);
            assert!(this.revival.state == revival::State::Running && this.revival.stops.is_empty());
            assert_eq!(this.selected_paths.as_slice(), [COPY], "the selection stays");
        });
    }

    fn classes_step(&mut self, step: usize) {
        match step {
            0 => self.menu(Command::Duplicate),
            1 => {
                self.write_script_file(BASE, "class_name Plateforme\nextends MeshInstance3D\n\n@export var vitesse := 2.0\n");
                self.write_script_file("stage/glissante.gd", "extends Plateforme\n\n@export var suivante: Plateforme\n@export var pause := 1.5\n");
                self.look_outside();
            }
            2 => {
                self.assert_kept("connaît la nouvelle classe Plateforme");
                assert_eq!(self.class("Plateforme"), Some(("MeshInstance3D".into(), format!("res://{BASE}"))));
                self.with(|this| {
                    assert!(this.document.dirty() && this.document.can_undo());
                    this.set_node_resource_file(COPY, "script", Some("res://stage/glissante.gd".into())).unwrap();
                });
            }
            3 => {
                let exported = self.exported();
                assert!(["vitesse", "suivante", "pause"].iter().all(|name| exported.contains(&(*name).to_owned())), "{exported:?}");
                println!("CLASSES OUTSIDE PASS a class another program wrote, and a script that extends it");
                self.entity
                    .update(self.cx, |this, cx| {
                        this.create_file(NewFile::Script, "tapis").unwrap();
                        this.files.created = None;
                        let path = this.files.root().join("tapis.gd");
                        this.open_script(&path, cx);
                        assert!(this.script.open.as_mut().unwrap().buffer.replace_all("class_name Tapis\nextends Plateforme\n\n@export var couleur := Color.RED\n"));
                    })
                    .unwrap();
            }
            4 => {
                crate::demo::clip("new-class");
                self.show_result();
                self.with(|this| assert!(this.save_script()));
            }
            5 => {
                self.assert_kept("connaît la nouvelle classe Tapis");
                assert_eq!(self.class("Tapis"), Some(("Plateforme".into(), "res://tapis.gd".into())));
                self.show_result();
                // The node has no script again.
                self.menu(Command::Undo);
            }
            6 => {
                assert_eq!(self.exported().len(), 0);
                self.with(|this| this.set_node_resource_file(COPY, "script", Some("res://tapis.gd".into())).unwrap());
            }
            7 => {
                assert_eq!(self.exported().len(), 2, "couleur and vitesse");
                self.with(|this| {
                    let scripts = this.properties.groups.iter().filter(|group| group.script);
                    assert!(scripts.clone().count() > 0 && scripts.clone().all(|group| this.properties.open.contains(&group.name)), "the new script's variables open");
                    // Its variables come into view, below the transform.
                    this.properties.scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(-290.)));
                });
                self.show_result();
                crate::demo::clip_end();
                println!("CLASSES SAVE PASS a class written and saved here");
                crate::demo::clip("new-export");
                self.with(|this| {
                    let open = this.script.open.as_mut().unwrap();
                    let text = open.buffer.text() + "@export var largeur := 3.0\n";
                    assert!(open.buffer.replace_all(&text));
                });
                self.show_result();
                self.with(|this| assert!(this.save_script()));
            }
            8 => {
                self.assert_kept("tapis.gd enregistré");
                assert!(self.exported().contains(&"largeur".to_owned()), "a variable saved here shows at once");
                self.show_result();
                crate::demo::clip_end();
                // The script it extends, by another program.
                self.write_script_file(BASE, "class_name Plateforme\nextends MeshInstance3D\n\n@export var vitesse := 2.0\n@export var hauteur := 1.0\n");
                self.look_outside();
            }
            9 => {
                assert_eq!(self.exported().len(), 4, "couleur, largeur, vitesse and hauteur");
                println!("CLASSES EXPORT PASS new exported variables, saved here and by another program");
                self.menu(Command::Save);
            }
            10 => {
                self.with(|this| {
                    assert!(!this.any_dirty(), "{}", this.status);
                    this.move_files(vec![(PathBuf::from(BASE), PathBuf::from("plateforme.gd"))]).unwrap();
                });
            }
            11 => {
                self.assert_kept("a repris la classe Plateforme");
                assert_eq!(self.class("Plateforme").unwrap().1, "res://plateforme.gd");
                assert_eq!(self.exported().len(), 4);
                self.with(|this| this.files_history(false));
            }
            12 => {
                assert_eq!(self.class("Plateforme").unwrap().1, format!("res://{BASE}"));
                assert_eq!(self.exported().len(), 4);
                println!("CLASSES MOVE PASS the script of a class moves, there and back");
                self.write_script_file("perdue.gd", "class_name Perdue\n");
                self.look_outside();
            }
            13 => {
                assert_eq!(self.class("Perdue").unwrap().0, "RefCounted");
                self.with(|this| std::fs::remove_file(this.files.root().join(Path::new("perdue.gd"))).unwrap());
                self.look_outside();
            }
            14 => {
                self.assert_kept("a oublié la classe Perdue");
                assert_eq!(self.class("Perdue"), None);
                println!("CLASSES GONE PASS a class whose script is deleted");
                let known = self.with(|this| this.classes.known.clone());
                for class in known.iter().filter(|class| !class.path.starts_with("res://__workbench/")) {
                    println!("CLASS {} {} {}", class.name, class.base, class.path);
                }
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
            let (mut step, mut since) = (0, Instant::now());
            while step <= STEPS {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "classes step {step}: {}", this.status);
                            this.busy()
                                || !this.classes.settled()
                                || this.external.running()
                                || this.properties.pending.is_some()
                                || this.properties.pending_edit.is_some()
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    println!("CLASSES STEP {step} after {} ms", since.elapsed().as_millis());
                    if step < STEPS {
                        (Test { entity: &entity, window, cx }).classes_step(step);
                        window.refresh();
                    }
                    since = Instant::now();
                    step += 1;
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
