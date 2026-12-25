//! The `crash` mode, in two launches. In the first, Godot's preview is killed
//! three times and frozen twice, then the editor kills itself with unsaved work in two scenes and
//! a script. The second finds that work, takes it back and saves it.

use super::materials::Test;
use crate::commands::Command;
use crate::{TestInput, Workbench, revival, run_test_input};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

const STAGE_COPY: &str = "ExtraFloor1Copy";
const COIN_COPY: &str = "CircleCopy";
const SCRIPT_END: &str = "\n# Pas encore enregistré\n";

/// What a step waits for, besides the editor being idle.
enum Next {
    Step,
    Stops(usize),
    /// The preview has told these cameras.
    View(String),
    /// The user is told that the preview does not answer, or no longer is.
    Silent(bool),
    /// Godot has this node selected.
    Chosen(&'static str),
    /// The unsaved work is in its file, or no longer has one.
    Copy(bool),
    End,
}

impl Test<'_> {
    pub(super) fn menu(&mut self, command: Command) {
        run_test_input(TestInput::Menu(command), self.window, self.cx);
    }

    pub(super) fn banner(&mut self, name: &str) {
        self.with(|this| this.test.points.clear());
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
        let at = self.with(|this| *this.test.points.get(&format!("banner:{name}")).unwrap_or_else(|| panic!("no {name} button: {}", this.status)));
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    /// Whether the scene has the copied node, in its text and in Godot's tree.
    pub(super) fn copied(&mut self, name: &str) -> [bool; 2] {
        self.with(|this| [this.document.text().contains(&format!("[node name=\"{name}\"")), this.nodes.iter().any(|node| node.name == name)])
    }

    /// Lets the reader of a demo see the result.
    pub(super) fn show_result(&mut self) {
        if crate::demo::recording() {
            for _ in 0..2 {
                self.window.draw(self.cx).clear(self.cx);
            }
            crate::demo::frame(self.window, 1500, None);
        }
    }

    fn kill_preview(&mut self) {
        self.with(|this| this.engine.kill());
    }

    /// Godot stays alive and no longer runs, or runs again.
    fn freeze_preview(&mut self, frozen: bool) {
        let id = self.with(|this| this.engine.id());
        // SAFETY: a signal to the process this editor started.
        assert_eq!(unsafe { libc::kill(id.cast_signed(), if frozen { libc::SIGSTOP } else { libc::SIGCONT }) }, 0);
    }

    fn crash_step(&mut self, step: usize, view: &mut String) -> Next {
        match step {
            0 => {
                self.menu(Command::Duplicate);
                Next::Step
            }
            1 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| {
                    assert!(this.document.dirty());
                    *view = this.revival.view.take().expect("the preview told its cameras");
                    this.send("orbit 140 60");
                });
                Next::Step
            }
            2 => {
                // The view was emptied: this one comes after the turn.
                let turned = self.with(|this| this.revival.view.clone());
                let Some(turned) = turned.filter(|turned| turned != view) else { return Next::View(String::new()) };
                *view = turned;
                self.kill_preview();
                Next::Stops(1)
            }
            3 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| {
                    assert_eq!(this.selected_paths.as_slice(), [STAGE_COPY], "the selection stays");
                    assert!(this.document.dirty() && this.status.contains("a redémarré"), "{}", this.status);
                    this.revival.view = None;
                });
                Next::View(view.clone())
            }
            4 => {
                println!("CRASH RESTART PASS the scene, the selection and the camera come back");
                self.menu(Command::Undo);
                Next::Step
            }
            5 => {
                assert_eq!(self.copied(STAGE_COPY), [false; 2]);
                self.with(|this| assert!(!this.document.dirty()));
                self.menu(Command::Redo);
                Next::Step
            }
            6 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.kill_preview();
                Next::Stops(2)
            }
            7 => {
                self.kill_preview();
                Next::Stops(3)
            }
            8 => {
                self.with(|this| assert!(this.revival.state == revival::State::Stopped, "{}", this.status));
                // What makes Godot stop can be undone without it.
                self.menu(Command::Undo);
                Next::Step
            }
            9 => {
                assert!(!self.copied(STAGE_COPY)[0]);
                self.menu(Command::Redo);
                Next::Step
            }
            10 => {
                assert!(self.copied(STAGE_COPY)[0]);
                self.banner("restart");
                Next::Step
            }
            11 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| assert!(this.revival.state == revival::State::Running, "{}", this.status));
                println!("CRASH BANNER PASS after three stops, the user starts the preview again");
                crate::demo::clip("preview-stops");
                self.freeze_preview(true);
                Next::Silent(true)
            }
            12 => {
                self.show_result();
                self.freeze_preview(false);
                Next::Silent(false)
            }
            13 => {
                self.show_result();
                self.with(|this| assert!(this.status.contains("répond de nouveau"), "{}", this.status));
                self.freeze_preview(true);
                Next::Silent(true)
            }
            14 => {
                self.banner("restart");
                Next::Silent(false)
            }
            15 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| assert!(this.revival.state == revival::State::Running && this.document.dirty(), "{}", this.status));
                self.show_result();
                crate::demo::clip_end();
                println!("CRASH FROZEN PASS a preview that stops answering is told, waited for, then started again");
                self.with(|this| this.open_tab(Path::new("coin/coin.tscn")).unwrap());
                Next::Step
            }
            16 => {
                self.with(|this| this.select("Circle", false));
                Next::Chosen("Circle")
            }
            17 => {
                self.menu(Command::Duplicate);
                Next::Step
            }
            18 => {
                assert_eq!(self.copied(COIN_COPY), [true; 2]);
                self.with(|this| this.switch_tab(0).unwrap());
                self.entity
                    .update(self.cx, |this, cx| {
                        let path = this.files.root().join("coin/coin.gd");
                        this.open_script(&path, cx);
                        let open = this.script.open.as_mut().expect("the script opens");
                        let text = open.buffer.text() + SCRIPT_END;
                        assert!(open.buffer.replace_all(&text));
                    })
                    .unwrap();
                Next::Copy(true)
            }
            19 => {
                println!("CRASH KILL");
                // SAFETY: a signal to this process, which ends here as a crash would end it.
                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                unreachable!()
            }
            _ => unreachable!(),
        }
    }

    fn recover_step(&mut self, step: usize) -> Next {
        match step {
            0 => {
                self.with(|this| assert!(!this.any_dirty(), "nothing changes before the user's choice"));
                assert_eq!(self.copied(STAGE_COPY), [false; 2]);
                self.banner("recover");
                Next::Step
            }
            1 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| {
                    assert!(this.status.starts_with("Travail récupéré."), "{}", this.status);
                    assert!(!this.recovery.offers() && this.document.dirty());
                    assert!(this.script.open.as_ref().unwrap().buffer.text().ends_with(SCRIPT_END));
                });
                self.menu(Command::Undo);
                Next::Step
            }
            2 => {
                assert_eq!(self.copied(STAGE_COPY), [false; 2]);
                self.with(|this| assert!(!this.document.dirty(), "undo shows the version of the disk"));
                self.menu(Command::Redo);
                Next::Step
            }
            3 => {
                assert_eq!(self.copied(STAGE_COPY), [true; 2]);
                self.with(|this| {
                    assert!(this.save() && this.save_script(), "{}", this.status);
                    let coin = (0..this.tabs.entries.len()).find(|index| this.tab_scene(*index) == "coin/coin.tscn").expect("the coin's tab is back");
                    this.switch_tab(coin).unwrap();
                });
                Next::Step
            }
            4 => {
                assert_eq!(self.copied(COIN_COPY), [true; 2]);
                self.with(|this| assert!(this.save(), "{}", this.status));
                Next::Copy(false)
            }
            5 => {
                self.with(|this| assert!(!this.any_dirty()));
                println!("CRASH RECOVER PASS two scenes and a script, undone, redone and saved");
                self.menu(Command::Quit);
                Next::End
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
            let (mut step, mut next, mut view) = (0, Next::Step, String::new());
            let second = entity.update(cx, |this, _| this.recovery.offers()).unwrap();
            while !matches!(next, Next::End) {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < Duration::from_secs(80), "crash step {step}: {}", this.status);
                            this.busy()
                                || this.properties.pending.is_some()
                                || match &next {
                                    Next::Stops(count) => this.revival.stops.len() < *count,
                                    Next::View(view) if view.is_empty() => this.revival.view.is_none(),
                                    Next::View(view) => this.revival.view.as_ref() != Some(view),
                                    Next::Silent(silent) => this.revival.silent != *silent || this.revival.active(),
                                    Next::Chosen(node) => *this.selected_paths != [*node],
                                    Next::Copy(kept) => !this.copy_settled(*kept),
                                    Next::Step | Next::End => false,
                                }
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    let mut test = Test { entity: &entity, window, cx };
                    next = if second { test.recover_step(step) } else { test.crash_step(step, &mut view) };
                    if !matches!(&next, Next::View(view) if view.is_empty()) {
                        step += 1;
                    }
                    window.refresh();
                })
                .unwrap();
            }
        })
        .detach();
}
