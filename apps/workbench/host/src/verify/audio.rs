//! The `audio` mode, with real clicks: buses added, named and sent to one
//! another, a volume dragged and typed, effects with their settings in the
//! inspector, then everything undone and redone.

use super::interface::Interface;
use super::shader_editor::run;
use crate::audio::Bus;
use crate::layout::Panel;
use crate::{TestInput, Workbench, demo, run_test_input, test_text};
use std::path::Path;
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Pixels, Point, WeakEntity, Window, point, px};

/// The gestures of this test, which leaves the edited file for Godot to read.
const STEPS: usize = 30;

impl Interface<'_> {
    /// Clicks a control of the panel or of the inspector, its bus brought into view.
    fn tap(&mut self, bus: usize, name: &str) {
        self.with(|this| {
            this.audio.show_bus(bus);
            this.properties.verify_points.clear();
            this.test.points.clear();
        });
        let at = self.find(name);
        run_test_input(TestInput::Click(at), self.window, self.cx);
        self.draw();
    }

    /// Where a control is, the panel scrolled until it shows, as a hand does.
    fn find(&mut self, name: &str) -> Point<Pixels> {
        self.draw();
        let scrolls = name.starts_with("audio:") && !["audio:close", "audio:layout"].contains(&name);
        if scrolls && self.with(|this| this.audio.scroll_to(this.properties.verify_points.get(name).copied())) {
            self.draw();
        }
        self.with(|this| *this.properties.verify_points.get(name).or_else(|| this.test.points.get(name)).unwrap_or_else(|| panic!("{name} was not drawn: {}", this.status)))
    }

    /// Drags a control onto another one, `below` its middle.
    fn carry(&mut self, from: &str, to: impl FnOnce(&mut Self) -> Point<Pixels>) {
        let start = self.find(from);
        let modifiers = Modifiers::default();
        let step = |test: &mut Self, position| {
            test.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers }), test.cx);
            test.draw();
        };
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: start, click_count: 1, ..Default::default() }), self.cx);
        step(self, start + point(px(6.), px(0.)));
        let end = to(self);
        step(self, end);
        step(self, end);
        self.snap_picture();
        self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: end, modifiers, click_count: 1 }), self.cx);
        self.draw();
    }

    /// What Godot's meters show for a bus: the loudest of its bars.
    fn level(&mut self, bus: usize) -> f32 {
        self.with(|this| this.audio.levels.get(bus).map_or(0., |channels| channels.iter().map(|channel| channel.left[0]).fold(0., f32::max)))
    }

    fn write(&mut self, bus: usize, name: &str, text: &str) {
        self.tap(bus, name);
        test_text(text, self.window, self.cx);
        self.key("enter");
    }

    fn layout_text(&mut self) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join("default_bus_layout.tres")).unwrap())
    }

    #[track_caller]
    fn written(&mut self, line: &str) {
        let text = self.layout_text();
        assert!(text.contains(line), "{line} is missing: {text}");
    }

    fn buses(&mut self) -> Vec<Bus> {
        self.with(|this| this.audio.buses.clone())
    }

    fn snap_picture(&mut self) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, 900, None);
        }
    }

    fn audio(&mut self, step: usize) -> bool {
        if self.with(|this| this.audio.waiting()) {
            return false;
        }
        match step {
            0 => {
                demo::clip("audio-buses");
                self.press("bottom:Audio");
                self.shows(&[Panel::Audio, Panel::Viewport]);
                // The edge over the panel, pulled up.
                self.with(|this| this.layout.set_share(&[true, false], 0.3));
                self.draw();
            }
            1 => {
                let buses = self.buses();
                assert_eq!(buses.iter().map(|bus| bus.name.as_str()).collect::<Vec<_>>(), ["Master"]);
                self.tap(0, "audio:add");
            }
            2 => {
                self.written("bus/1/name = &\"New Bus\"\n");
                self.written("uid=\"uid://g2q1vh0tegry\"");
                self.write(1, "audio:name:1", "Musique");
            }
            3 => self.tap(1, "audio:add"),
            4 => self.write(2, "audio:name:2", "Ambiance"),
            5 => {
                self.tap(2, "audio:choose:send:2");
                self.snap_picture();
                self.tap(2, "audio:menu:Musique");
            }
            6 => {
                self.written("bus/2/send = &\"Musique\"\n");
                self.write(1, "audio:name:1", "Music");
            }
            7 => {
                self.written("bus/1/name = &\"Music\"\n");
                self.written("bus/2/send = &\"Music\"\n");
                println!("AUDIO BUSES PASS added, named, and sent to a bus whose name changes");
                self.with(|this| this.audio.show_bus(1));
                self.draw();
                let area = self.with(|this| this.audio.fader_of(1));
                let (top, low) = (area.center(), gpui::point(area.center().x, area.top() + area.size.height * 0.62));
                let before = self.layout_text();
                let modifiers = Modifiers::default();
                self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: top, click_count: 1, ..Default::default() }), self.cx);
                self.window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: low, pressed_button: Some(MouseButton::Left), modifiers }), self.cx);
                self.snap_picture();
                assert_eq!(self.layout_text(), before, "the file waits for the button");
                self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: low, modifiers, click_count: 1 }), self.cx);
            }
            8 => {
                let volume = self.buses()[1].volume;
                // 45 × (0.38 − 1)³ on Godot's scale.
                assert!((volume + 10.7).abs() < 0.8, "{volume}");
                assert!(self.layout_text().contains("bus/1/volume_db = -1"), "{}", self.layout_text());
                self.tap(1, "audio:options:1");
                self.snap_picture();
                self.tap(1, "audio:menu:Taper le volume…");
                test_text("-6", self.window, self.cx);
                self.key("enter");
            }
            9 => {
                self.written("bus/1/volume_db = -6.0\n");
                println!("AUDIO VOLUME PASS dragged on Godot's scale, then typed");
                self.tap(1, "audio:choose:effect:1");
                self.snap_picture();
                self.tap(1, "audio:menu:Amplify");
            }
            10 => {
                self.written("[sub_resource type=\"AudioEffectAmplify\"");
                self.tap(1, "audio:effect:1:0");
            }
            11 => {
                self.shows(&[Panel::Audio, Panel::Inspector]);
                self.snap_picture();
                self.write(1, "prop:audio:volume_db", "3");
            }
            12 => {
                self.written("volume_db = 3.0\n");
                self.snap_picture();
                println!("AUDIO EFFECT PASS its settings show in the inspector");
                self.with(|this| this.edit_bus("effect_add", 1, serde_json::json!({ "value": "Reverb" })).unwrap());
            }
            13 => self.carry("audio:effect:1:1", |test| test.find("audio:effect:1:0") - point(px(0.), px(6.))),
            14 => {
                let effects: Vec<_> = self.buses()[1].effects.iter().map(|effect| effect.name.clone()).collect();
                assert_eq!(effects, ["Reverb", "Amplify"]);
                self.with(|this| assert_eq!(this.audio.chosen, Some((1, 1)), "the inspector keeps its effect"));
                self.tap(1, "audio:enabled:1:0");
            }
            15 => {
                self.written("bus/1/effect/0/enabled = false\n");
                self.tap(1, "audio:mute:1");
            }
            16 => {
                self.written("bus/1/mute = true\n");
                // To the other bus, and back.
                self.carry("audio:effect:1:0", |test| test.find("audio:choose:effect:2"));
            }
            17 => {
                let buses = self.buses();
                assert_eq!((buses[1].effects.len(), buses[2].effects[0].name.as_str(), buses[2].effects[0].enabled), (1, "Reverb", false));
                self.with(|this| assert_eq!(this.audio.chosen, Some((1, 0)), "the inspector keeps its effect"));
                self.carry("audio:effect:2:0", |test| test.find("audio:effect:1:0") - point(px(0.), px(6.)));
            }
            18 => {
                self.carry("audio:grip:1", |test| test.find("audio:end"));
            }
            19 => {
                let buses = self.buses();
                assert_eq!((buses[1].name.as_str(), buses[2].name.as_str(), buses[2].effects.len()), ("Ambiance", "Music", 2));
                self.with(|this| assert_eq!(this.audio.chosen, Some((2, 1))));
                self.tap(2, "audio:close");
                self.with(|this| assert!(this.audio.chosen.is_none()));
                self.tap(1, "audio:choose:effect:1");
                self.key("escape");
                self.with(|this| this.send("audio_probe Ambiance"));
            }
            20 => {
                if self.level(1) < 0.3 {
                    return false;
                }
                assert!(self.level(2) < 0.1, "only the bus that plays");
                self.snap_picture();
                demo::clip_end();
                self.with(|this| this.send("audio_probe "));
            }
            21 => {
                if self.level(1) > 0. {
                    return false;
                }
                println!("AUDIO LEVELS PASS they rise with the sound, then fall");
                let at = self.find("audio:grip:1");
                run_test_input(TestInput::Click(at), self.window, self.cx);
                self.key("cmd-d");
            }
            22 => {
                assert_eq!(self.buses()[2].name, "Ambiance Copy");
                let at = self.find("audio:grip:2");
                run_test_input(TestInput::Click(at), self.window, self.cx);
                self.key("cmd-backspace");
            }
            23 => {
                assert_eq!(self.buses().len(), 3, "the copy is gone, not the node");
                println!("AUDIO ORDER PASS effects and buses change place");
                let edited = self.layout_text();
                self.with(|this| this.audio.kept = edited);
            }
            24 => {
                // ⌘Z in the panel, until nothing is left.
                if self.buses().len() > 1 {
                    self.key("cmd-z");
                    return false;
                }
                let text = self.layout_text();
                assert_eq!(text, "[gd_resource type=\"AudioBusLayout\" format=3 uid=\"uid://g2q1vh0tegry\"]\n\n[resource]\n", "the first file");
                self.with(|this| assert!(!this.document.dirty(), "the scene has nothing to undo"));
            }
            25 => {
                let kept = self.with(|this| this.audio.kept.clone());
                if self.layout_text() != kept {
                    self.key("cmd-shift-z");
                    return false;
                }
                println!("AUDIO UNDO PASS back to the first file, and forward again");
            }
            26 => {
                // A file written by another program shows when the panel opens again.
                self.press("bottom:Audio");
                self.hides(&[Panel::Audio]);
                self.draw();
                let changed = self.layout_text().replace("&\"Ambiance\"", "&\"Décor\"");
                self.with(|this| std::fs::write(this.files.root().join("default_bus_layout.tres"), changed).unwrap());
                self.press("bottom:Audio");
                self.draw();
                self.with(|this| assert!(this.audio.waiting(), "read again"));
            }
            27 => {
                assert_eq!(self.buses()[1].name, "Décor", "the name the other program wrote");
                self.with(|this| std::fs::write(this.files.root().join("default_bus_layout.tres"), &this.audio.kept).unwrap());
                self.with(|this| this.save_bus_layout(Path::new("sons/mix.tres"), false)).unwrap();
                println!("AUDIO FILE PASS another program's change shows when the panel opens");
            }
            28 => {
                self.with(|this| assert!(this.audio.file().ends_with("sons/mix.tres")));
                let (first, second) = (self.layout_text(), self.with(|this| std::fs::read_to_string(this.files.root().join("sons/mix.tres")).unwrap()));
                assert!(first.lines().next() != second.lines().next() && first.lines().skip(1).eq(second.lines().skip(1)), "the same buses under another identifier");
                self.tap(0, "audio:layout");
                self.tap(0, "audio:menu:Charger la disposition par défaut");
            }
            29 => {
                self.with(|this| assert!(this.audio.file().ends_with("default_bus_layout.tres")));
                println!("AUDIO LAYOUT PASS saved as another file, then back to the project's own");
            }
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "AUDIO", STEPS, |test, step| test.audio(step));
}
