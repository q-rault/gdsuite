//! The `daylight` mode, in Godot's interface: the preview sun and environment turned
//! off and on, set, then added to the scene, which goes without them from then on.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::Command;
use crate::{Workbench, demo};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, PlatformInput, WeakEntity, Window};

const STEPS: usize = 17;

impl Interface<'_> {
    /// What the preview lights the scene with: its sun, then its environment.
    fn lit(&mut self) -> Option<[bool; 2]> {
        self.with(|this| this.test.places.as_ref().map(|places| places.daylight))
    }

    fn daylight(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.with(|this| {
                    this.layout.set_share(&[], 0.16);
                    this.layout.set_share(&[true], 0.84);
                });
                self.select_nodes(&["."]);
            }
            1 => {
                self.with(|this| this.send("frame"));
                self.ask_places_at("[]");
            }
            2 => {
                let Some(lit) = self.lit() else { return false };
                assert_eq!(lit, [true, true], "as in Godot, a scene without light is lit");
                demo::clip("daylight");
                self.show(None);
                self.press("daylight:PreviewSun");
                self.ask_places_at("[]");
            }
            3 => {
                let Some(lit) = self.lit() else { return false };
                assert_eq!(lit, [false, true]);
                self.show(None);
                self.press("daylight:PreviewEnvironment");
                self.ask_places_at("[]");
            }
            4 => {
                let Some(lit) = self.lit() else { return false };
                assert_eq!(lit, [false, false]);
                self.show(None);
                self.press("daylight:PreviewSun");
                self.press("daylight:PreviewEnvironment");
                self.press("daylight:DaylightSettings");
                println!("DAYLIGHT SWITCH PASS the sun and the sky go and come back");
            }
            5 => self.type_field("daylight:Altitude", "12"),
            6 => self.type_field("daylight:SunColor", "#FFB070"),
            7 => self.type_field("daylight:Sky", "#5A4A8C"),
            8 => {
                self.press("daylight:Tonalité filmique");
                self.show(None);
                println!("DAYLIGHT SETTINGS PASS the sun is low, and the sky takes another color");
                self.press("daylight:add:DirectionalLight3D");
            }
            9 => {
                if !self.with(|this| this.document.dirty()) {
                    return false;
                }
                self.holds("light_color = Color(1, 0.6901961, 0.4392157, 1)");
                self.ask_places_at("[]");
            }
            10 => {
                let Some(lit) = self.lit() else { return false };
                assert_eq!(lit, [false, true], "the sun of the scene takes over");
                self.press("daylight:PreviewSun");
                assert!(self.with(|this| this.status.contains("DirectionalLight3D")));
                self.show(None);
                self.key("cmd-z");
            }
            11 => self.ask_places_at("[]"),
            12 => {
                let Some(lit) = self.lit() else { return false };
                assert_eq!(lit, [true, true]);
                let position = self.at("daylight:add:WorldEnvironment");
                let modifiers = Modifiers { shift: true, ..Modifiers::default() };
                self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, ..Default::default() }), self.cx);
            }
            13 => {
                if !self.with(|this| this.document.dirty()) {
                    return false;
                }
                self.holds("type=\"DirectionalLight3D\"");
                self.holds("type=\"ProceduralSkyMaterial\"");
                self.ask_places_at("[]");
            }
            14 => {
                if self.lit().is_none() {
                    return false;
                }
                self.show(None);
                demo::clip_end();
                println!("DAYLIGHT SCENE PASS the scene gets the nodes, and the previews give way");
                self.command(Command::Save);
            }
            15 => {
                self.with(|this| this.daylight_shown = true);
                assert!(self.with(|this| !this.document.dirty()));
            }
            _ => {
                self.key("escape");
                assert!(self.with(|this| !this.daylight_shown), "Escape closes the settings");
            }
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "DAYLIGHT", STEPS, |test, step| test.daylight(step));
}
