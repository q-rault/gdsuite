//! The `presets` mode: the Zones, Duo, Documents, Linear and Autour de l’objet
//! interfaces, with real clicks. The areas change, split and close; the code
//! opens beside the view; every text file has the same editor, with its path
//! and the lines that stay in sight; the code follows the chosen node.

use super::interface::Interface;
use crate::commands::{Command, ProfileId};
use crate::layout::{Dock, Panel};
use crate::script::outline::Language;
use crate::theme::{ColorsId, Mode, StyleId};
use crate::{Workbench, demo};
use gpui::{App, WeakEntity, Window};

const STEPS: usize = 35;

/// Layouts with the style and the colors of others, as someone would mix them.
const MIXED: [(ProfileId, StyleId, ColorsId, Mode); 6] = [
    (ProfileId::Duo, StyleId::Blender, ColorsId::Catppuccin, Mode::Dark),
    (ProfileId::Zones, StyleId::Linear, ColorsId::Linear, Mode::Light),
    (ProfileId::Object, StyleId::Workbench, ColorsId::Godot, Mode::Light),
    (ProfileId::Documents, StyleId::Godot, ColorsId::Blender, Mode::Light),
    (ProfileId::Godot, StyleId::Blender, ColorsId::Blender, Mode::Dark),
    (ProfileId::Workbench, StyleId::Linear, ColorsId::Linear, Mode::Dark),
];

impl Interface<'_> {
    /// Shows one state in the recording.
    fn pause(&mut self, hold: u32) {
        self.draw();
        demo::frame(self.window, hold, None);
    }

    fn shown_file(&mut self) -> String {
        self.with(|this| this.script.open.as_ref().map(|open| open.resource.clone()).unwrap_or_default())
    }

    /// Scrolls the code so that a line is the first one, or as near as it goes.
    fn scroll_code(&mut self, line: usize) {
        let state = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
        state.update(self.cx, |state, cx| {
            let height = f64::from(f32::from(state.line_height().unwrap()));
            state.set_scroll_y_f64(-(line as f64) * height, cx);
        });
        self.draw();
    }

    /// The lines over the text, from their points.
    fn sticky(&mut self) -> Vec<usize> {
        self.with(|this| this.test.points.clear());
        self.draw();
        let mut lines: Vec<usize> = self.with(|this| this.test.points.keys().filter_map(|name| name.strip_prefix("sticky:")?.parse().ok()).collect());
        lines.sort_unstable();
        lines
    }

    fn line_of(&mut self, start: &str) -> usize {
        self.with(|this| this.script.open.as_ref().unwrap().buffer.lines().iter().position(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no line starts with {start}")))
    }

    fn open_from_files(&mut self, file: &str) {
        self.filter("Filtrer les fichiers", file.rsplit('/').next().unwrap());
        self.key("enter");
        let at = self.file(file);
        self.double_click(at);
    }

    fn find_node(&mut self, path: &str) {
        self.filter("Filtrer les nœuds", path.rsplit('/').next().unwrap());
        self.key("enter");
        self.press(&format!("row:{path}"));
    }

    fn presets(&mut self, step: usize) -> bool {
        // The preview answers a little later which node is chosen.
        if let Some(chosen) = [(15, "Coins/Coin1"), (16, "Coins")].into_iter().find_map(|(at, node)| (at == step).then_some(node))
            && self.with(|this| this.selected_paths.as_slice() != [chosen])
        {
            return false;
        }
        match step {
            0 => {
                self.command(Command::Profile(ProfileId::Zones));
                self.shows(&[Panel::Viewport, Panel::Script, Panel::Scene, Panel::Inspector]);
                demo::clip("preset-zones");
                self.pause(1500);
                // Properties become the files: the panel was not shown yet.
                self.press("area:Inspector");
                self.pause(1500);
                self.press("type:Inspector:Files");
                self.shows(&[Panel::Files, Panel::Viewport, Panel::Script]);
                self.hides(&[Panel::Inspector]);
            }
            1 => {
                self.open_from_files("player/player.gd");
                assert_eq!(self.shown_file(), "res://player/player.gd");
                self.shows(&[Panel::Viewport, Panel::Script]);
            }
            2 => {
                let from = self.line_of("func _physics_process");
                assert!(self.sticky().is_empty(), "nothing is hidden at the top");
                self.scroll_code(from + 40);
                let sticky = self.sticky();
                assert_eq!(sticky[0], from, "the function stays over its lines: {sticky:?}");
                self.pause(2500);
                demo::save_last("preset-zones.png");
                self.press(&format!("sticky:{from}"));
                self.draw();
                self.with(|this| assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor.line, from));
                self.press("trail:symbol");
                self.pause(1800);
                self.press("trail:symbol:adjust_facing()");
                let facing = self.line_of("func adjust_facing");
                for _ in 0..4 {
                    self.draw();
                }
                self.with(|this| assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor.line, facing));
                println!("PRESETS CODE PASS the lines around stay, and the path goes to a function");
            }
            3 => {
                // The other files have the same editor.
                for (file, language, symbol) in [("project.godot", Language::Config, "application"), ("README.md", Language::Markdown, "Platformer 3D")] {
                    self.open_from_files(file);
                    self.with(|this| {
                        let open = this.script.open.as_ref().unwrap();
                        assert_eq!((open.resource.as_str(), open.language), (format!("res://{file}").as_str(), language));
                        assert!(open.outline().symbols.iter().any(|found| found.label == symbol), "{:?}", open.outline().symbols);
                    });
                }
                self.shows(&[Panel::Viewport, Panel::Script]);
                self.press("trail:file");
                self.pause(1800);
                self.press("trail:file:player.gd");
                assert_eq!(self.shown_file(), "res://player/player.gd");
                println!("PRESETS FILES PASS settings and notes open in the editor of the scripts");
            }
            4 => {
                self.press("area:Script");
                self.press("split:Vertical:Script");
                // The first editor not shown yet, and the list to choose another one.
                self.shows(&[Panel::Inspector, Panel::Script, Panel::Viewport]);
                self.pause(1500);
                self.press("type:Inspector:Output");
                self.shows(&[Panel::Output, Panel::Script]);
                self.pause(1500);
                // Two areas already shown trade places.
                self.press("area:Output");
                self.press("type:Output:Scene");
                self.shows(&[Panel::Output, Panel::Scene]);
                self.press("area:Output");
                self.pause(1200);
                self.press("area:close:Output");
                self.hides(&[Panel::Output]);
                self.shows(&[Panel::Viewport, Panel::Script, Panel::Scene, Panel::Files]);
                println!("PRESETS ZONES PASS an area changes, splits, trades and closes");
            }
            5 => {
                self.press("space:Animation");
                self.shows(&[Panel::Viewport, Panel::Animation, Panel::Inspector]);
                self.pause(1500);
                self.press("space:Débogage");
                self.shows(&[Panel::Debugger, Panel::Script, Panel::Output]);
                self.pause(1500);
                self.press("space:Code");
                // Its changes were kept, until it is reset.
                self.shows(&[Panel::Files, Panel::Scene]);
                self.command(Command::ResetLayout);
                self.hides(&[Panel::Files]);
                self.shows(&[Panel::Inspector]);
                demo::clip_end();
                println!("PRESETS SPACES PASS each workspace keeps its areas");
            }
            6 => {
                self.command(Command::Profile(ProfileId::Duo));
                demo::clip("preset-duo");
                self.shows(&[Panel::Viewport, Panel::Script]);
                self.hides(&[Panel::Scene, Panel::Inspector]);
                self.pause(1800);
                self.press("side:Left");
                self.shows(&[Panel::Scene, Panel::Files, Panel::Viewport, Panel::Script]);
            }
            7 => {
                // The icons are read between two steps.
                self.pause(1500);
                demo::save_last("preset-duo.png");
                self.key("cmd-e");
                self.shows(&[Panel::Script, Panel::Scene]);
                self.hides(&[Panel::Viewport]);
                self.pause(1200);
                // The keys are in the text now, and ⌘E still answers.
                self.key("cmd-e");
                self.shows(&[Panel::Viewport, Panel::Scene]);
                self.hides(&[Panel::Script]);
                self.pause(1200);
            }
            8 => {
                // A file opens beside the view, never in its place.
                self.open_from_files("player/follow_camera.gd");
                self.shows(&[Panel::Viewport, Panel::Script]);
                assert_eq!(self.shown_file(), "res://player/follow_camera.gd");
                self.pause(1500);
                demo::clip_end();
                println!("PRESETS DUO PASS the view, both, then the code, and the sides on request");
            }
            9 => {
                self.command(Command::Profile(ProfileId::Documents));
                demo::clip("preset-documents");
                self.shows(&[Panel::Viewport, Panel::Files, Panel::Inspector]);
                self.pause(1500);
                self.open_from_files("coin/coin.tscn");
            }
            10 => {
                self.with(|this| assert_eq!(this.scene, "coin/coin.tscn"));
                self.press("document:player/player.gd");
                self.shows(&[Panel::Script]);
                self.hides(&[Panel::Viewport]);
                self.pause(1500);
                self.press("document:stage/stage.tscn");
            }
            11 => {
                self.with(|this| assert_eq!(this.scene, "stage/stage.tscn"));
                self.shows(&[Panel::Viewport]);
                self.pause(1200);
                self.press("documents:beside");
                self.shows(&[Panel::Viewport, Panel::Script]);
                self.pause(1800);
                demo::save_last("preset-documents.png");
                self.press("documents:beside");
                // The row scrolls to the document that opens.
                self.open_from_files("README.md");
                self.press("document:close:README.md");
                self.with(|this| assert!(!this.script.scripts().any(|open| open.resource.ends_with("README.md"))));
                self.open_from_files("coin/coin.tscn");
            }
            12 => {
                self.press("document:close:coin/coin.tscn");
            }
            13 => {
                self.with(|this| assert_eq!(this.tabs.entries.len(), 1));
                demo::clip_end();
                println!("PRESETS DOCUMENTS PASS scenes and files are tabs of one row");
                // A scene as text asks nothing, and its undo stays apart.
                self.filter("Filtrer les fichiers", "stage.tscn");
                let at = self.file("stage/stage.tscn");
                run_click(self, at);
                self.command(Command::OpenAsText);
                assert_eq!(self.shown_file(), "res://stage/stage.tscn");
                self.press("trail:symbol");
                self.press("trail:symbol:node ExtraFloor1");
                let line = self.line_of("[node name=\"ExtraFloor1\"");
                self.with(|this| assert_eq!(this.script.open.as_ref().unwrap().buffer.cursor.line, line));
                println!("PRESETS TEXT PASS a scene opens as text, at one of its nodes");
                self.open_from_files("game.tscn");
            }
            14 => {
                self.command(Command::Profile(ProfileId::Object));
                demo::clip("preset-object");
                self.shows(&[Panel::Viewport, Panel::Scene, Panel::Inspector]);
                self.pause(1500);
                self.find_node("Coins/Coin1");
            }
            15 => {
                self.draw();
                self.press("object:Code");
                self.shows(&[Panel::Script, Panel::Viewport]);
                assert_eq!(self.shown_file(), "res://coin/coin.gd", "the script of the instance");
                self.pause(1800);
                demo::save_last("preset-object.png");
                self.find_node("Coins");
            }
            16 => {
                self.at("object:attach");
                self.with(|this| assert_eq!(this.script.follows.missing.as_deref(), Some("Coins")));
                self.pause(1500);
                self.press("object:Signaux");
                self.with(|this| assert!(this.signals_shown()));
                self.pause(1500);
                self.press("object:Propriétés");
                self.with(|this| assert!(!this.signals_shown()));
                self.press("object:Animations");
                self.shows(&[Panel::Animation, Panel::Viewport]);
                self.pause(1200);
                demo::clip_end();
                println!("PRESETS OBJECT PASS the code, the signals and the animations of the chosen node");
            }
            17 => {
                // From the window: each interface is one click away, Godot's included.
                self.press("space:layouts");
                self.press("interface:Godot");
                assert!(crate::theme::godot());
                self.shows(&[Panel::Scene, Panel::Files, Panel::Viewport, Panel::Inspector]);
                self.press("interface:Workbench");
                self.with(|this| assert_eq!(this.layout.dock, Some(Dock::Tabs { panels: vec![Panel::Viewport], active: Panel::Viewport })));
                self.press("interface:Zones");
                self.shows(&[Panel::Viewport, Panel::Script]);
                self.press("interface:Linear");
                self.with(|this| assert_eq!(this.layout.look(), crate::commands::Look::of(ProfileId::Linear)));
                self.key("cmd-,");
                self.shows(&[Panel::Scene, Panel::Viewport, Panel::Inspector]);
                self.hides(&[Panel::Files, Panel::Script]);
                println!("PRESETS SWITCH PASS the seven interfaces from the window");
            }
            18 => {
                demo::clip("preset-linear");
                self.pause(1800);
                self.press("tab:Files");
                self.pause(1200);
                self.open_from_files("player/player.gd");
                self.shows(&[Panel::Files, Panel::Script, Panel::Inspector]);
                self.hides(&[Panel::Viewport]);
                self.pause(1800);
                demo::save_last("preset-linear-code.png");
                self.press("document:game.tscn");
                self.press("tab:Scene");
                self.shows(&[Panel::Scene, Panel::Viewport]);
                self.pause(1500);
                demo::save_last("preset-linear.png");
                demo::clip_end();
                println!("PRESETS LINEAR PASS a sidebar, then one row of scenes and files");
                demo::clip("preset-looks");
                self.key("cmd-,");
                self.pause(2500);
                demo::save_last("look-menu.png");
                // The parts are folded, and what is a preset is not saved again.
                self.with(|this| this.test.points.clear());
                self.draw();
                self.with(|this| assert!(this.test.points.contains_key("interface:Duo") && !this.test.points.contains_key("style:Godot") && !this.test.points.contains_key("preset:save")));
                self.press("look:parts");
                self.pause(1500);
            }
            // Each part changes alone, from its own row.
            19..=30 if step % 2 == 1 => {
                let (layout, style, colors, mode) = MIXED[(step - 19) / 2];
                if step > 19 {
                    self.key("cmd-,");
                }
                self.press(&format!("arrange:{layout:?}"));
                self.press(&format!("style:{style:?}"));
                self.press(&format!("colors:{colors:?}"));
                self.press(&format!("mode:{mode:?}"));
                let look = self.with(|this| this.layout.look());
                assert_eq!((look.interface, look.style, look.colors, crate::theme::mode()), (layout, style, colors, mode));
                assert_eq!((crate::theme::style_id(), crate::theme::current(), crate::theme::dark()), (style, colors, mode == Mode::Dark));
                assert_eq!(crate::theme::godot(), layout == ProfileId::Godot, "the layout alone decides the structure");
                self.with(|this| assert!(!ProfileId::ALL.iter().any(|id| look.is(*id)) && this.layout.presets().next().is_none()));
            }
            // The icons of the new mode are read by now.
            19..=30 => {
                const STILLS: [[&str; 2]; 6] = [
                    ["look-0-strip.png", "look-0.png"],
                    ["look-1-strip.png", "look-1.png"],
                    ["look-2-strip.png", "look-2.png"],
                    ["look-3-strip.png", "look-3.png"],
                    ["look-4-strip.png", "look-4.png"],
                    ["look-5-strip.png", "look-5.png"],
                ];
                let [strip, closed] = STILLS[(step - 19) / 2];
                self.pause(1500);
                demo::save_last(strip);
                self.key("cmd-,");
                self.pause(2000);
                demo::save_last(closed);
            }
            31 => {
                println!("PRESETS LOOKS PASS any layout with any style, any colors, dark or light");
                self.key("cmd-,");
                self.press("preset:save");
                for name in ["Zones", "Le mien"] {
                    crate::test_text(name, self.window, self.cx);
                    self.draw();
                    self.key("enter");
                    if name == "Zones" {
                        self.with(|this| assert!(this.layout.presets().next().is_none(), "the name of an interface stays its own"));
                        for _ in 0..name.len() {
                            self.key("backspace");
                        }
                    }
                }
                self.with(|this| assert_eq!(this.layout.presets().map(|(name, _)| name.to_owned()).collect::<Vec<_>>(), ["Le mien"]));
                self.pause(1500);
                demo::save_last("look-saved.png");
            }
            32 => {
                self.press("interface:Zones");
                self.press("mode:Dark");
                self.with(|this| assert!(this.layout.look().is(ProfileId::Zones)));
                self.press("preset:Le mien");
                let look = self.with(|this| this.layout.look());
                let (layout, style, colors, _) = MIXED[5];
                assert_eq!((look.interface, look.style, look.colors), (layout, style, colors));
                assert_eq!(crate::theme::mode(), Mode::Dark, "a preset leaves the mode alone");
                self.pause(1500);
            }
            33 => {
                self.press("preset:close:Le mien");
                self.with(|this| assert!(this.layout.presets().next().is_none() && this.layout.look().style == MIXED[5].1, "what is used stays"));
                self.press("interface:Godot");
                self.press("mode:Light");
                self.key("cmd-,");
            }
            _ => {
                self.pause(1500);
                demo::save_last("look-godot-light.png");
                demo::clip_end();
                println!("PRESETS OWN PASS a preset saved, brought back, then deleted");
                self.with(|this| assert!(!this.document.dirty() && !this.script_dirty(), "looking changes nothing"));
            }
        }
        true
    }
}

fn run_click(test: &mut Interface, at: gpui::Point<gpui::Pixels>) {
    crate::run_test_input(crate::TestInput::Click(at), test.window, test.cx);
    test.draw();
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    super::shader_editor::run(entity, window, cx, "PRESETS", STEPS, |test, step| test.presets(step));
}
