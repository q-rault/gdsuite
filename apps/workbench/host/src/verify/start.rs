//! The `start` mode, with real clicks: the list of projects, a search, a
//! project without scenes, then a new project that opens in an editor of its
//! own. That editor checks its scene, and its menu opens the window again.

use crate::start::{Screen, Start};
use crate::{TestInput, Workbench, commands, run_test_input};
use gpui::{App, Context, Keystroke, WeakEntity, Window};
use std::time::{Duration, Instant};

struct Test<'a> {
    entity: &'a WeakEntity<Start>,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Test<'_> {
    fn with<R>(&mut self, read: impl FnOnce(&mut Start, &App) -> R) -> R {
        self.entity.update(self.cx, |this, cx| read(this, cx)).unwrap()
    }

    fn draw(&mut self) {
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
    }

    fn click(&mut self, name: &str) {
        self.with(|this, _| this.points.clear());
        self.draw();
        let at = self.with(|this, _| *this.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")));
        let size = self.window.viewport_size();
        assert!(at.x < size.width && at.y < size.height, "{name} is outside the window: {at:?}");
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn key(&mut self, key: &str) {
        self.draw();
        let key = Keystroke::parse_with_os(&crate::keys::local(key), self.cx.platform_info().os).unwrap();
        self.window.dispatch_keystroke(key, self.cx);
    }

    /// Types over the text of the focused field.
    fn write(&mut self, text: &str) {
        self.key("cmd-a");
        for ch in text.chars() {
            let key = Keystroke { key: ch.to_lowercase().to_string(), key_char: Some(ch.to_string()), ..Default::default() };
            self.window.dispatch_keystroke(key, self.cx);
        }
        self.draw();
        crate::demo::frame(self.window, 700, None);
    }

    fn names(&mut self) -> Vec<String> {
        self.with(|this, cx| this.shown(cx).into_iter().map(|project| project.name).collect())
    }

    fn selected(&mut self) -> String {
        self.with(|this, _| this.selected.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned())
    }

    fn step(&mut self, step: usize) {
        match step {
            0 => {
                self.draw();
                crate::demo::frame(self.window, 1200, None);
                assert_eq!(self.names(), ["Platformer 3D", "Prototype vide"], "Workbench's project, then the one only Godot lists");
                self.key("down");
                assert_eq!(self.selected(), "vide");
                self.key("up");
                assert_eq!(self.selected(), "platformer");
                self.click("project:vide");
                assert_eq!(self.selected(), "vide");
            }
            1 => {
                // The click left the search field; the list has only one scene-less project.
                self.click("open-selected");
                self.with(|this, _| assert!(matches!(this.screen, Screen::FirstScene(_)), "{:?} {}", this.screen, this.error));
                self.click("back");
                self.write("plat");
                assert_eq!(self.names(), ["Platformer 3D"]);
                println!("START LIST PASS sorted, searched, and a project without scenes");
            }
            2 => {
                self.click("new");
                self.write("Platformer");
                self.click("create");
                self.with(|this, _| assert!(this.error.contains("contient déjà des fichiers"), "{}", this.error));
            }
            3 => {
                self.write("Mon jeu d’été");
                self.with(|this, cx| {
                    assert!(this.error.is_empty(), "typing clears the error: {}", this.error);
                    assert_eq!(this.new_folder(cx), this.parent.join("mon-jeu-d-ete"));
                });
                self.click("renderer:Compatibilité");
                self.click("root:Node2D");
                self.click("create");
                self.with(|this, _| assert!(this.error.is_empty(), "{}", this.error));
                println!("START CREATE PASS refused over files, then created");
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(window: &mut Window, cx: &mut Context<Start>) {
    cx.spawn_in(window, async move |entity, cx| {
        let start = Instant::now();
        let mut step = 0;
        loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let open = cx.update(|window, cx| {
                // Opened from the menu of the editor that this test opened.
                if step == 0 && entity.update(cx, |this, _| this.screen == Screen::New).unwrap() {
                    println!("START MENU PASS the editor opens the window of projects");
                    window.remove_window();
                    return;
                }
                if step < 4 {
                    (Test { entity: &entity, window, cx }).step(step);
                    step += 1;
                    return;
                }
                window.draw(cx).clear(cx);
                crate::demo::frame(window, 50, None);
                let error = entity.update(cx, |this, _| this.error.clone()).unwrap();
                assert!(error.is_empty(), "{error}");
                assert!(start.elapsed() < crate::verify::patience(60), "the new project did not open");
            });
            // `Start` closes its window once the editor it opened has quit well.
            if open.is_err() || entity.upgrade().is_none() {
                break;
            }
        }
    })
    .detach();
}

/// The editor opened on the first scene of a project: `verify` names its root's class.
pub(crate) fn verify_opened(window: &mut Window, cx: &mut Context<Workbench>) {
    cx.spawn_in(window, async move |entity, cx| {
        let start = Instant::now();
        loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let done = entity.update_in(cx, |this, window, cx| {
                assert!(start.elapsed() < crate::verify::patience(30), "the scene did not show: {}", this.status);
                if !this.frames || this.nodes.is_empty() {
                    return false;
                }
                let nodes: Vec<_> = this.nodes.iter().map(|row| (row.name.as_str(), row.class.as_str())).collect();
                assert_eq!(nodes, [("Main", this.verify.as_deref().unwrap())]);
                assert!(!this.document.dirty());
                this.run_command(commands::Command::NewProject, window, cx);
                assert!(this.status.starts_with("Ouverture demandée"), "{}", this.status);
                println!("START OPENED PASS {}", this.scene);
                window.remove_window();
                true
            });
            if done.unwrap_or(true) {
                break;
            }
        }
    })
    .detach();
}
