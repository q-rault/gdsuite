//! The `comfort` mode: the size of the text, the density and the user's own
//! colors, from the menu of the looks, then all of them in a saved preset.

use super::interface::Interface;
use super::shader_editor::run;
use crate::commands::{Command, ProfileId};
use crate::own_colors::{Own, Slot};
use crate::theme::{ColorsId, Density, Mode, TextSize};
use crate::{TestInput, Workbench, demo, run_test_input, test_text, theme};
use gpui::{App, WeakEntity, Window, point, px};

const STEPS: usize = 12;

impl Interface<'_> {
    /// From one row of the tree to the next.
    fn row_height(&mut self) -> f32 {
        let first = self.at("row:.");
        let rows: Vec<f32> = self.with(|this| this.test.points.iter().filter(|(name, _)| name.starts_with("row:")).map(|(_, at)| f32::from(at.y - first.y)).collect());
        rows.into_iter().filter(|gap| *gap > 0.).fold(f32::MAX, f32::min)
    }

    fn end_of_menu(&mut self) {
        self.with(|this| this.workspace_controls.scroll.scroll_to_bottom());
        self.draw();
        self.draw();
    }

    fn own(&mut self) -> Own {
        self.with(|this| this.layout.own())
    }

    /// Types one of the two colors.
    fn type_own(&mut self, slot: Slot, text: &str) {
        self.draw();
        let at = self.with(|this| this.properties.verify_points[&format!("own:text:{slot:?}")]);
        run_test_input(TestInput::Click(at), self.window, self.cx);
        test_text(text, self.window, self.cx);
        self.key("enter");
        self.with(|this| assert!(this.number_input.is_none(), "{}", this.status));
    }

    fn comfort(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.command(Command::Profile(ProfileId::Documents));
                assert_eq!(self.row_height(), 23.);
                demo::clip("text-size");
                self.show(None);
                self.key("cmd-,");
                self.press("look:parts");
                self.end_of_menu();
                self.show(None);
                self.press("text:Larger");
                self.end_of_menu();
                self.press("density:Airy");
                self.end_of_menu();
                self.show(None);
                demo::save_last("comfort-menu.png");
                self.key("escape");
            }
            1 => {
                self.show(None);
                demo::save_last("comfort-large.png");
                assert_eq!(self.row_height(), theme::scaled(23.));
                assert_eq!(theme::scaled(23.), 35., "a row follows its text and the density");
                assert_eq!(self.with(|this| this.layout.room()), (TextSize::Larger, Density::Airy));
                self.command(Command::TextSize(TextSize::Small));
                self.command(Command::Density(Density::Compact));
            }
            2 => {
                assert_eq!(self.row_height(), 19.);
                self.show(None);
                demo::save_last("comfort-small.png");
                self.command(Command::TextSize(TextSize::Normal));
                self.command(Command::Density(Density::Normal));
                assert_eq!(self.row_height(), 23.);
                demo::clip_end();
                println!("COMFORT ROOM PASS the rows follow the size of the text and the density");
            }
            3 => {
                demo::clip("own-colors");
                self.key("cmd-,");
                self.end_of_menu();
                self.press("colors:Own");
                self.end_of_menu();
                self.show(None);
                assert_eq!(self.own(), Own::default());
                self.press("own:Accent");
                self.end_of_menu();
                self.show(None);
            }
            4 => {
                // Orange is a twelfth of the way along the hues.
                let hue = self.at("own:Hue");
                let shades = self.at("own:Shades");
                for (from, to) in [(hue, hue - point(px(78.), px(0.))), (shades, shades + point(px(80.), px(-38.)))] {
                    run_test_input(TestInput::Drag { start: from, end: to, cancel: false, snap: false }, self.window, self.cx);
                    self.show(None);
                }
                let accent = self.own().accent;
                let [r, g, b] = [16, 8, 0].map(|shift| accent >> shift & 0xff);
                assert!(r > 200 && r > g && g > b, "{accent:06x} is no orange");
                assert_eq!(theme::get().accent, accent, "the window has it at once");
                assert_eq!(theme::get().accent_ink, 0x000000, "black is read better on it");
            }
            5 => self.type_own(Slot::Ground, "#1D2B2A"),
            6 => {
                assert_eq!(theme::get().panel, 0x1d2b2a);
                self.end_of_menu();
                self.show(None);
                demo::save_last("own-colors.png");
                println!("COMFORT COLORS PASS an accent picked, a ground typed, and the rest follows");
                self.press("preset:save");
                test_text("Forêt", self.window, self.cx);
                self.draw();
                self.key("enter");
                self.with(|this| this.workspace_controls.scroll.scroll_to_top_of_item(0));
            }
            7 => {
                self.command(Command::Mode(Mode::Light));
                self.end_of_menu();
                self.type_own(Slot::Ground, "#EAF3E6");
                assert_eq!((theme::get().panel, self.own().dark), (0xeaf3e6, 0x1d2b2a), "each mode has its ground");
                self.show(None);
                demo::save_last("own-colors-light.png");
            }
            8 => {
                self.type_own(Slot::Accent, "#8040C0");
                self.show(None);
                self.command(Command::Mode(Mode::Dark));
                self.press("interface:Workbench");
                assert_eq!(theme::current(), ColorsId::Workbench);
            }
            9 => {
                self.show(None);
                self.press("preset:Forêt");
                let own = self.own();
                assert!(theme::current() == ColorsId::Own && own.dark == 0x1d2b2a && own.accent != 0x8040c0, "the preset has its own colors: {own:?}");
                assert_eq!(theme::get().accent, own.accent);
            }
            10 => {
                self.show(None);
                self.key("cmd-,");
            }
            _ => {
                self.show(None);
                demo::save_last("own-colors-window.png");
                demo::clip_end();
                println!("COMFORT PRESET PASS a preset keeps the colors it was saved with");
                self.with(|this| assert!(!this.document.dirty() && !this.script_dirty()));
            }
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "COMFORT", STEPS, |test, step| test.comfort(step));
}
