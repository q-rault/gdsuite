//! The `batch` mode, with real clicks: nodes found by class and value in four
//! scenes, the effect of a new value, one write in all of them, one undo and
//! one redo, then a calculation on a variable of a script.

use super::materials::Test;
use crate::layout::Panel;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 14;

impl Test<'_> {
    fn nodes(&mut self) -> Vec<String> {
        self.with(|this| this.batch.lines())
    }

    fn on_disk(&mut self, scene: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(scene)).unwrap())
    }

    fn batch_step(&mut self, step: usize) {
        const FOUND: [&str; 7] = [
            "x batch/arena.tscn:Hero 37",
            "x batch/arena.tscn:Guest 1 (défaut)",
            "- batch/arena.tscn:MobA 7 (batch/mob.tscn)",
            "- batch/arena.tscn:MobB 7 (batch/mob.tscn)",
            "x batch/boss.tscn:. 39",
            "x batch/camp.tscn:Guard 5",
            "x batch/mob.tscn:. 7",
        ];
        match step {
            0 => self.entity.update(self.cx, |this, cx| this.open_batch(cx)).unwrap(),
            1 => {
                self.with(|this| assert!(this.panel_shown(Panel::Nodes)));
                self.fill("batch:query", "type:CharacterBody3D scene:batch prop:collision_mask");
            }
            2 => {
                assert_eq!(self.nodes(), FOUND);
                println!("BATCH FIND PASS own values, defaults and values of an instance");
                self.fill("batch:value", "3");
            }
            3 => {
                let expected: Vec<_> = FOUND.iter().map(|line| format!("{line} > 3")).collect();
                assert_eq!(self.nodes(), expected);
                self.fill("batch:value", "beaucoup");
            }
            4 => {
                assert!(self.nodes().iter().all(|line| line.contains(" ! Valeur invalide")), "{:?}", self.nodes());
                self.fill("batch:value", "3");
            }
            5 => {
                println!("BATCH PREVIEW PASS the effect before any change, and a refused value");
                self.with(|this| assert!(!this.document.dirty()));
                self.hit("batch:apply");
            }
            6 => {
                self.with(|this| {
                    assert!(this.status.starts_with("5 nœuds modifiés dans 4 scènes"), "{}", this.status);
                    assert!(this.document.dirty() && this.document.text().matches("collision_mask = 3\n").count() == 2);
                });
                // The boss now takes the same value from the mob: it writes none.
                assert!(!self.on_disk("batch/boss.tscn").contains("collision_mask"));
                for scene in ["batch/camp.tscn", "batch/mob.tscn"] {
                    assert!(self.on_disk(scene).contains("collision_mask = 3\n"), "{scene}");
                }
                println!("BATCH APPLY PASS four scenes, the open one without saving it");
                test_key("cmd-z", self.window, self.cx);
            }
            7 => {
                assert_eq!(self.nodes(), FOUND);
                self.with(|this| assert!(!this.document.dirty(), "one undo takes all back"));
                println!("BATCH UNDO PASS one undo for the four scenes");
                test_key("cmd-shift-z", self.window, self.cx);
            }
            8 => {
                assert!(self.nodes().iter().all(|line| line.contains(" 3")), "{:?}", self.nodes());
                println!("BATCH REDO PASS");
                self.fill("batch:query", "type:Mob speed>1");
            }
            9 => {
                assert_eq!(self.nodes(), ["- batch/arena.tscn:MobA 2.0 (batch/mob.tscn)", "x batch/arena.tscn:MobB 6.0", "x batch/boss.tscn:. 8.0", "x batch/mob.tscn:. 2.0"]);
                self.fill("batch:value", "x * 1.5");
            }
            10 => {
                assert_eq!(self.nodes()[1..], ["x batch/arena.tscn:MobB 6.0 > 9.0", "x batch/boss.tscn:. 8.0 > 12.0", "x batch/mob.tscn:. 2.0 > 3.0"]);
                self.hit("batch:apply");
            }
            11 => {
                assert_eq!(self.nodes()[0], "- batch/arena.tscn:MobA 3.0 (batch/mob.tscn)", "the instance follows its scene");
                println!("BATCH SCRIPT PASS a class_name, a script variable and a calculation");
                self.fill("batch:query", "guard scene:batch");
            }
            12 => self.hit("batch:node:batch/camp.tscn:Guard"),
            13 => {
                self.with(|this| assert_eq!((this.scene.as_str(), this.selected_paths.as_slice()), ("batch/camp.tscn", ["Guard".to_owned()].as_slice())));
                self.with(|this| {
                    let arena = this.tabs.entries.iter_mut().flatten().find(|tab| tab.scene == "batch/arena.tscn").unwrap();
                    arena.document.save().unwrap();
                });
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
            for step in 0..STEPS {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let waiting = cx
                        .update(|window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                            entity
                                .update(cx, |this, _| {
                                    assert!(start.elapsed() < crate::verify::patience(80), "batch step {step}: {}", this.status);
                                    this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.batch.busy() || this.external.running()
                                })
                                .unwrap()
                        })
                        .unwrap();
                    if !waiting {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_millis(if crate::demo::enabled() { 1200 } else { 0 })).await;
                cx.update(|window, cx| {
                    Test { entity: &entity, window, cx }.batch_step(step);
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
