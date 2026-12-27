//! The `script-editor` mode, in Godot's interface: the script editor's menus and
//! keys, its two lists, its folds, its warnings and its two arrows.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::layout::Panel;
use crate::inspector::InputTarget;
use crate::script::buffer::Pos;
use crate::script::navigate::Prompt;
use crate::{Workbench, demo};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, WeakEntity, Window, point, px};

const PLAYER: &str = "res://player/player.gd";
const ENEMY: &str = "res://enemy/enemy.gd";
const COIN: &str = "res://coin/coin.gd";
const STEPS: usize = 16;

impl Interface<'_> {
    /// Drags from a control to another, as the lists of files are ordered.
    fn drag(&mut self, from: &str, to: &str) {
        let (from, to) = (self.at(from), self.at(to));
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count: 1, ..Default::default() }), self.cx);
        for position in [from + point(px(3.), px(6.)), to] {
            self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(button), modifiers }), self.cx);
            self.draw();
        }
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count: 1 }), self.cx);
        self.draw();
    }

    /// The names drawn with this beginning, from top to bottom.
    fn drawn(&mut self, start: &str) -> Vec<String> {
        self.with(|this| this.test.points.clear());
        self.draw();
        self.with(|this| {
            let mut all: Vec<_> = this.test.points.iter().filter_map(|(name, at)| Some((at.y, name.strip_prefix(start)?.to_owned()))).collect();
            all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            all.into_iter().map(|(_, name)| name).collect()
        })
    }

    fn breakpoints(&mut self) -> Vec<usize> {
        self.with(|this| this.debugger.breakpoints.all().map(|(_, line)| line).collect())
    }

    /// Full screen outside macOS, where its keys are not those of the find bar.
    fn full_screen(&mut self) {
        if crate::keys::MAC {
            return;
        }
        let before = self.window.is_fullscreen();
        for full in [!before, before] {
            self.with(|this| this.script.editing = true);
            self.draw();
            self.key("ctrl-cmd-f");
            self.with(|this| assert!(this.script.prompt.is_none(), "⇧F11 does not search"));
            assert_eq!(self.window.is_fullscreen(), full);
        }
    }

    /// AltGr on Windows, which says Ctrl and Alt: the key comes back alone after this step.
    fn alt_gr(&mut self, keys: &[&'static str]) {
        for key in keys {
            self.window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), self.cx);
        }
    }

    /// Accents on a French keyboard, where they need AltGr, in a field that has the keys.
    /// These keys type at once, unlike those of `alt_gr`.
    #[cfg(windows)]
    fn accents(&mut self) {
        let keyboard = crate::system::keyboard::french::French::plug();
        for (key, alt_gr) in [("2", true), ("n", false), ("2", true), ("space", false), ("2", true), ("x", false), ("a", false)] {
            keyboard.press(key, alt_gr, |keystroke| {
                let event = gpui::KeyDownEvent { keystroke, is_held: false, prefer_character_input: alt_gr };
                self.window.dispatch_event(PlatformInput::KeyDown(event), self.cx).propagate
            });
        }
    }

    #[cfg(not(windows))]
    fn accents(&mut self) {}

    fn script_editor(&mut self, step: usize) -> bool {
        match step {
            0 => {
                // Room for all of Godot's bar in the test's small window.
                self.with(|this| {
                    this.layout.set_share(&[], 0.14);
                    this.layout.set_share(&[true], 0.86);
                });
                demo::clip("script-godot");
                self.open_file("player.gd", "player/player.gd");
                self.filter("Filtrer les fichiers", "");
                self.key("enter");
                self.shows(&[Panel::Script]);
                assert_eq!(self.held().0, PLAYER);
                self.click_code(false, 0);
                self.picture();
                println!("SCRIPT EDITOR OPEN PASS in Godot's layout");
            }
            1 => {
                assert_eq!(self.drawn("method:"), ["sort", "_physics_process", "adjust_facing"]);
                self.press("method:adjust_facing");
                assert_eq!(self.cursor(), (178, 5));
                self.picture();
                self.code_key("cmd-ctrl-j");
                self.with(|this| assert!(this.script.prompt_active, "⌃⌘J asks for a function"));
                self.key("escape");
                self.filter("Filtrer les méthodes", "phys");
                assert_eq!(self.drawn("method:"), ["sort", "_physics_process"]);
                self.key("enter");
                self.filter("Filtrer les méthodes", "");
                self.key("enter");
                self.click_code(false, 0);
                println!("SCRIPT EDITOR METHODS PASS the list goes to a method, and filters");
            }
            2 => {
                let before = self.held().1;
                self.put_cursor(9, 0);
                self.choose_in("Édition", &["Ligne", "Commenter ou décommenter"]);
                assert!(self.held().1.contains("\n#const SHOOT_SCALE"), "{}", self.held().1);
                self.key("cmd-k");
                self.code_key("cmd-shift-down");
                assert_eq!(self.held().1.matches("SHOOT_SCALE: float").count(), 2);
                self.key("cmd-shift-k");
                assert_eq!(self.held().1, before);
                // The keys belong to the editor in hand: ⌘D is the text's here, ⌘L asks for a line.
                self.choose_in("Atteindre", &["Atteindre la ligne…"]);
                self.with(|this| assert!(this.script.prompt_active));
                self.key("escape");
                self.full_screen();
                self.press("script:Débogage");
                self.picture();
                assert_eq!(self.drawn("script:menu:").len(), 5);
                self.key("escape");
                self.with(|this| assert!(this.script.ui.menu.is_none()));
                println!("SCRIPT EDITOR MENUS PASS lines, by the menu and by the keys");
            }
            3 if !cfg!(windows) => {}
            3 => {
                self.with(|this| this.script.editing = true);
                self.draw();
                self.key("cmd-f");
                self.draw();
                self.accents();
                // On a Polish keyboard, then on a French one.
                self.alt_gr(&["ctrl-alt-z->ż", "ctrl-alt-l->ł", "ctrl-alt-o->ó", "ctrl-alt-0->@"]);
            }
            4 if !cfg!(windows) => {}
            4 => {
                assert_eq!(self.with(|this| match &this.script.prompt {
                    Some(Prompt::Find(bar)) => bar.query.clone(),
                    _ => panic!("the find bar is not there any more"),
                }), "ñ~~xażłó@");
                assert_eq!(self.held().1.matches("SHOOT_SCALE: float").count(), 1, "nothing was undone");
                // The bar keeps its text for the next search.
                (0..9).for_each(|_| self.key("backspace"));
                self.key("escape");
                self.press("filter:Filtrer les méthodes");
                self.accents();
                self.alt_gr(&["ctrl-alt-3->#", "ctrl-alt-4->{"]);
            }
            5 => {
                if cfg!(windows) {
                    let typed = self.with(|this| this.number_input.take().filter(|input| input.target == InputTarget::MethodFilter).map(|input| input.text));
                    assert_eq!(typed.as_deref(), Some("ñ~~xa#{"));
                    self.filter("Filtrer les méthodes", "");
                    self.key("enter");
                    self.click_code(false, 0);
                    println!("SCRIPT EDITOR ALTGR PASS types in the find bar and in a filter, accents too");
                }
            }
            6 => {
                let before = self.held().1;
                self.with(|this| {
                    this.script.open.as_mut().unwrap().buffer.select(Pos::new(8, 0), Pos::new(9, 5));
                    this.script.editing = true;
                });
                self.draw();
                self.choose_in("Édition", &["Repli", "Créer une région de code"]);
                self.type_code("Tir");
                assert!(self.held().1.contains("\n#region Tir\nconst SHOOT_TIME: float = 1.5\nconst SHOOT_SCALE: float = 2.0\n#endregion\n"), "{}", self.held().1);
                let (_, rows) = self.view();
                self.code_key("cmd-ctrl-f");
                assert_eq!(self.view().1, rows - 3, "a region folds with its end, as in Godot");
                self.picture();
                self.code_key("cmd-ctrl-f");
                self.key("cmd-z");
                self.key("cmd-z");
                if self.held().1 != before {
                    self.key("cmd-z");
                }
                assert_eq!(self.held().1, before);
                println!("SCRIPT EDITOR REGION PASS named while it is made, then folded");
            }
            7 => {
                let (_, rows) = self.view();
                self.choose_in("Édition", &["Repli", "Replier toutes les lignes"]);
                assert!(self.view().1 < 60, "{} rows of {rows}", self.view().1);
                self.picture();
                // A jump into a fold opens it.
                self.press("method:_physics_process");
                self.key("cmd-f");
                crate::test_text("reset_physics_interpolation", self.window, self.cx);
                self.key("enter");
                self.key("escape");
                assert_eq!(self.cursor().0, 42);
                self.draw();
                let shown = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
                assert!(!shown.read(self.cx).display_map().is_folded_at(34), "the function found in is open");
                self.with(|this| this.script.editing = true);
                self.choose_in("Édition", &["Repli", "Déplier toutes les lignes"]);
                assert_eq!(self.view().1, rows);
                println!("SCRIPT EDITOR FOLD PASS every block, and a place found opens its own");
            }
            8 => {
                self.put_cursor(37, 0);
                self.key(if crate::keys::MAC { "cmd-shift-b" } else { "f9" });
                self.put_cursor(45, 0);
                self.choose_in("Atteindre", &["Points d’arrêt", "Ajouter ou retirer un point d’arrêt"]);
                assert_eq!(self.breakpoints(), [37, 45]);
                self.key("ctrl-.");
                assert_eq!(self.cursor().0, 37, "after the last comes the first");
                self.picture();
                self.key("ctrl-,");
                assert_eq!(self.cursor().0, 45);
                self.key("cmd-shift-f9");
                assert!(self.breakpoints().is_empty());
                println!("SCRIPT EDITOR BREAKPOINTS PASS set, visited, all removed");
            }
            9 => {
                let end = self.with(|this| this.script.open.as_ref().unwrap().buffer.lines().len() - 1);
                self.put_cursor(end, 0);
                self.type_code("\n\nfunc _essai() -> void:\n\tvar inutile := 1\n");
            }
            10 => {
                let line = self.with(|this| {
                    let open = this.script.open.as_ref().unwrap();
                    open.diagnostics.iter().find(|found| found.message.contains("inutile")).map(|found| found.line)
                });
                let Some(line) = line else { return false };
                self.put_cursor(0, 0);
                self.press("script:warnings");
                self.press(&format!("script:problem:{}", line + 1));
                assert_eq!(self.cursor().0, line);
                self.picture();
                self.press("script:warnings");
                assert!(self.drawn("script:problem:").is_empty());
                self.with(|this| this.script.editing = true);
                while self.with(|this| this.script_dirty()) {
                    self.key("cmd-z");
                }
                println!("SCRIPT EDITOR WARNINGS PASS counted, listed, and a click goes there");
            }
            11 => {
                self.put_cursor(20, 0);
                self.entity
                    .update(self.cx, |this, cx| {
                        let path = this.files.root().join("enemy/enemy.gd");
                        this.open_script(&path, cx);
                    })
                    .unwrap();
                self.draw();
                self.put_cursor(33, 8);
                self.press("script:back");
                assert_eq!((self.held().0.as_str(), self.cursor()), (PLAYER, (20, 0)));
                self.press("script:forward");
                assert_eq!((self.held().0.as_str(), self.cursor()), (ENEMY, (33, 8)));
                self.picture();
                println!("SCRIPT EDITOR PLACES PASS back to a script, then forward again");
            }
            12 => {
                self.entity
                    .update(self.cx, |this, cx| {
                        let path = this.files.root().join("coin/coin.gd");
                        this.open_script(&path, cx);
                    })
                    .unwrap();
                self.draw();
                assert_eq!(self.files(), [PLAYER, ENEMY, COIN]);
                self.drag("script:file:coin.gd", "script:file:player.gd");
                assert_eq!(self.files(), [COIN, PLAYER, ENEMY]);
                self.picture();
                self.drag("script:file:coin.gd", "script:file:enemy.gd");
                assert_eq!(self.files(), [PLAYER, ENEMY, COIN]);
                self.filter("Filtrer les documents", "ene");
                assert_eq!(self.drawn("script:file:"), ["enemy.gd"]);
                self.key("enter");
                self.filter("Filtrer les documents", "");
                self.key("enter");
                println!("SCRIPT EDITOR LIST PASS dragged to another place, and filtered");
            }
            13 => {
                self.press("script:file:enemy.gd");
                self.draw();
                self.key("cmd-w");
                assert_eq!(self.files(), [PLAYER, COIN]);
                self.key("cmd-shift-t");
                assert_eq!(self.held().0, ENEMY);
                self.choose_in("Fichier", &["Fermer tout"]);
                assert!(self.files().is_empty());
                println!("SCRIPT EDITOR FILES PASS closed, opened again, all closed");
            }
            14 => {
                // A node's script opens in the same place.
                self.command(Command::TogglePanel(Panel::Script));
                self.hides(&[Panel::Script]);
            }
            15 => demo::clip_end(),
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "SCRIPT EDITOR", STEPS, |test, step| test.script_editor(step));
}
