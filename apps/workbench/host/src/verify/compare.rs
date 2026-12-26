//! The `compare` mode, with real clicks: the open scene next to its last
//! commit, in the panel and in the view, then an edit and its undo, an older
//! commit that uses a scene since deleted, and a 2D scene.

use super::materials::Test;
use crate::compare::Mark;
use crate::layout::Panel;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 10;

fn mark(path: &str, kind: &str, moved: bool) -> Mark {
    Mark { path: path.into(), kind: kind.into(), moved }
}

const TODAY: [&str; 5] = [
    "M Tower [Position: -4 ; 1 ; 0 > -4 ; 1 ; 3; Rotation: 0° ; 0° ; 0° > 0° ; 45° ; 0°]",
    "M Box [Nom: Crate > Box]",
    "M Lamp [light_energy: - > 3.0]",
    "A Step []",
    "S Wall []",
];

impl Test<'_> {
    fn lines(&mut self) -> Vec<String> {
        self.with(|this| this.compare.lines())
    }

    fn compare_step(&mut self, step: usize) {
        match step {
            0 => {
                self.entity.update(self.cx, |this, cx| this.toggle_panel(Panel::Compare, cx)).unwrap();
                // Room under the view for the other scenes.
                if crate::theme::godot() {
                    self.with(|this| this.layout.set_share(&[true, false], 0.3));
                }
            }
            1 => {
                assert_eq!(self.lines(), TODAY);
                self.with(|this| {
                    let (versions, others) = this.compare.listed();
                    assert_eq!(versions, ["Un mur à la place de la statue", "Première cour"]);
                    assert_eq!(others, ["compare/menu.tscn", "compare/yard.tscn"]);
                });
                println!("COMPARE PANEL PASS moved, renamed, changed, added and removed nodes");
                self.with(|this| {
                    let expected = [mark("Tower", "changed", true), mark("Box", "changed", false), mark("Lamp", "changed", false), mark("Step", "added", false), mark("Wall", "removed", true)];
                    assert_eq!(this.compare.marks, expected);
                });
                println!("COMPARE VIEW PASS Godot draws the older places");
                self.hit("compare:node:Lamp");
            }
            2 => {
                self.with(|this| {
                    let line = this.document.set_node_property("Lamp", "light_energy", Some("3.0"), None, &[], None).unwrap().unwrap();
                    this.stage_edit(line).unwrap();
                });
            }
            3 => {
                assert_eq!(self.lines(), [TODAY[0], TODAY[1], TODAY[3], TODAY[4]], "the edit is in the comparison before any save");
                test_key("cmd-z", self.window, self.cx);
            }
            4 => {
                assert_eq!(self.lines(), TODAY);
                self.with(|this| assert_eq!(this.compare.marks.len(), 5, "the view follows"));
                println!("COMPARE EDIT PASS followed, then undone");
                self.hit("compare:version:Première cour");
            }
            5 => {
                let lines = self.lines();
                assert!(lines.contains(&"S Statue []".to_owned()) && !lines.iter().any(|line| line.contains("Wall")), "{lines:?}");
                self.with(|this| {
                    assert!(this.compare.marks.contains(&mark("Statue", "removed", true)), "a stand-in for a deleted scene: {:?} {}", this.compare.marks, this.status);
                });
                println!("COMPARE OLDER PASS a commit that uses a deleted scene");
                self.hit("compare:view");
            }
            6 => {
                self.with(|this| assert!(this.compare.marks.is_empty()));
                self.hit("compare:view");
            }
            7 => {
                self.with(|this| assert!(!this.compare.marks.is_empty()));
                self.hit("compare:scene:compare/menu.tscn");
            }
            8 => {
                assert_eq!(self.lines(), ["M Skill [offset_top: 40.0 > 120.0; offset_bottom: 100.0 > 180.0]"]);
                self.with(|this| {
                    assert_eq!(this.compare.marks, [mark("Skill", "changed", true)]);
                });
                println!("COMPARE CANVAS PASS the older place of a control");
                self.entity.update(self.cx, |this, cx| this.toggle_panel(Panel::Compare, cx)).unwrap();
            }
            9 => self.with(|this| assert!(this.compare.lines().is_empty() && !this.document.dirty())),
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            for step in 0..STEPS {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let waiting = cx
                        .update(|window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                            entity
                                .update(cx, |this, _| {
                                    assert!(start.elapsed() < crate::verify::patience(80), "compare step {step}: {}", this.status);
                                    this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.compare.busy() || this.compare.waiting()
                                        // A click selects the node, once Godot answers.
                                        || step == 2 && this.selected_paths.as_slice() != ["Lamp"]
                                })
                                .unwrap()
                        })
                        .unwrap();
                    if !waiting {
                        break;
                    }
                }
                // Time to see each state in the recording.
                cx.background_executor().timer(Duration::from_millis(if crate::demo::enabled() { 1200 } else { 0 })).await;
                cx.update(|window, cx| {
                    Test { entity: &entity, window, cx }.compare_step(step);
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
