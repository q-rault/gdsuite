//! The `file-places` mode, in Godot's interface: favorites that Godot's editor
//! shares, the order of the files, and the arrows that go back to a place.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::{Command, ProfileId};
use crate::files::places::Sort;
use crate::layout::Panel;
use crate::{Workbench, demo};
use gpui::{App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, WeakEntity, Window, point, px};
use std::path::Path;

const STEPS: usize = 7;
const FAVORITES: &str = "/favorites";

impl Interface<'_> {
    fn marked(&mut self) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(".godot/editor/favorites")).unwrap_or_default())
    }

    fn file_menu(&mut self, file: &str, command: Command) {
        let at = self.file(file);
        crate::context_menu::test_right_click(at, self.window, self.cx);
        self.picture();
        self.press(&format!("menu:{}", command.label()));
        self.draw();
    }

    fn click_file_at(&mut self, file: &str) {
        let at = self.file(file);
        crate::run_test_input(crate::TestInput::Click(at), self.window, self.cx);
        self.draw();
    }

    fn drag_file(&mut self, from: &str, to: &str) {
        let (from, to) = (self.file(from), self.file(to));
        let button = MouseButton::Left;
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, click_count: 1, ..Default::default() }), self.cx);
        for position in [from + point(px(0.), px(8.)), to] {
            self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(button), modifiers: Default::default() }), self.cx);
            self.draw();
        }
        self.picture();
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers: Default::default(), click_count: 1 }), self.cx);
        self.draw();
    }

    fn file_chosen(&mut self) -> Option<String> {
        self.with(|this| this.files.selected.clone())
    }

    fn file_places(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.with(|this| {
                    this.layout.set_share(&[], 0.3);
                    this.layout.set_share(&[false], 0.3);
                });
                demo::clip("file-places");
                self.file(FAVORITES);
                self.file_menu("coin", Command::AddFavorite);
                assert_eq!(self.marked(), "res://coin/\n");
                self.picture();
            }
            1 => {
                self.filter("Filtrer les fichiers", "player gd");
                self.drag_file("player/player.gd", FAVORITES);
                assert_eq!(self.marked(), "res://coin/\nres://player/player.gd\n");
                self.filter("Filtrer les fichiers", "");
                self.key("enter");
                self.picture();
                self.file_menu("/favorites:player/player.gd", Command::RemoveFavorite);
                assert_eq!(self.marked(), "res://coin/\n");
                println!("FILE PLACES FAVORITES PASS a folder by its menu, a script dropped on the list, both in Godot's own file");
            }
            2 => {
                self.click_file_at("enemy");
                self.click_file_at("stage");
                let at = self.file("/favorites:coin");
                self.double_click(at);
                assert_eq!(self.file_chosen().as_deref(), Some("coin"));
                self.file("coin/coin.tscn");
                self.picture();
            }
            3 => {
                self.press("files-back");
                assert_eq!(self.file_chosen().as_deref(), Some("stage"));
                self.picture();
                self.press("files-back");
                assert_eq!(self.file_chosen().as_deref(), Some("enemy"));
                self.press("files-forward");
                self.press("files-forward");
                assert_eq!(self.file_chosen().as_deref(), Some("coin"));
                self.with(|this| assert!(!this.files.can_step(true)));
                self.picture();
                println!("FILE PLACES HISTORY PASS back twice and forward twice");
            }
            4 => {
                self.press("files-sort");
                self.picture();
                self.press("files:menu:Trier par nom (décroissant)");
                self.draw();
                let names = self.with(|this| this.files.entry_names());
                let place = |name: &str| names.iter().position(|entry| entry == name).unwrap();
                assert!(place("stage") < place("player") && place("coin/coin.tscn") < place("coin/coin.gd"), "{names:?}");
                self.picture();
                self.press("files-sort");
                self.press("files:menu:Trier par type (croissant)");
                self.draw();
                let names = self.with(|this| this.files.entry_names());
                let place = |name: &str| names.iter().position(|entry| entry == name).unwrap();
                assert!(place("player") < place("stage") && place("icon.webp") > place("game.tscn"), "{names:?}");
                assert_eq!(self.with(|this| this.layout.file_sort()), Sort::Type, "kept for the next launch");
                self.picture();
                demo::clip_end();
                println!("FILE PLACES SORT PASS by name and by type, from Godot's menu");
            }
            5 => {
                self.command(Command::Profile(ProfileId::Workbench));
                self.entity.update(self.cx, |this, cx| this.reveal_panel(Panel::Files, cx)).unwrap();
            }
            6 => {
                self.press("files-favorites");
                self.press("files:menu:coin");
                self.with(|this| assert_eq!(this.files.directory, Path::new("coin")));
                self.press("files-back");
                self.with(|this| assert_ne!(this.files.directory, Path::new("coin")));
                println!("FILE PLACES WORKBENCH PASS the same favorites and arrows, folder by folder");
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "FILE PLACES", STEPS, |test, step| test.file_places(step));
}
