//! Snapping in the 3D views, with Godot's rules: a switch, ⌘ held to turn it
//! the other way during a gesture, and ⇧ for a finer step. In the
//! Workbench interface, ⇧ alone also snaps, as it always did. The 2D view has
//! its own, in `canvas_snapping`.

use crate::commands::{Command, ProfileId};
use crate::inspector::InputTarget;
use crate::transform::Component;
use crate::{Workbench, theme};
use gpui::{Context, Div, Modifiers, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

/// The switch, and the steps the user chose: units, degrees, then percents.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Snapping {
    pub on: bool,
    steps: [Option<f64>; 3],
}

impl Snapping {
    /// Godot's steps, but a quarter of a unit in the Workbench.
    pub fn step(&self, component: Component, interface: ProfileId) -> f64 {
        let default = match component {
            Component::Position if interface == ProfileId::Godot => 1.,
            Component::Position => 0.25,
            Component::Rotation => 15.,
            Component::Scale => 10.,
        };
        self.steps[component.index()].filter(|step| step.is_finite() && *step > 0.).unwrap_or(default)
    }

    /// The step of a gesture with these keys held, or 0 when it moves freely.
    fn held(&self, component: Component, keys: Modifiers, interface: ProfileId) -> f64 {
        let step = self.step(component, interface);
        if self.on != crate::keys::command(keys) {
            // Godot divides its three steps by these.
            let finer = [10., 3., 2.][component.index()];
            if keys.shift { step / finer } else { step }
        } else if keys.shift && interface != ProfileId::Godot {
            step
        } else {
            0.
        }
    }
}

impl Workbench {
    /// What the preview reads for the gesture: a step in the 3D view, the keys held in
    /// the 2D one (1 for ⌘ and 2 for ⇧), 1 with ⇧ while painting.
    /// The keys held during a drag, as the 2D view and the handles read them.
    pub(crate) fn drag_keys(keys: Modifiers) -> u8 {
        u8::from(crate::keys::command(keys)) | u8::from(keys.shift) << 1 | u8::from(keys.alt) << 2
    }

    pub(crate) fn snap_step(&self, keys: Modifiers) -> f64 {
        if self.painting() {
            return f64::from(u8::from(keys.shift));
        }
        if self.canvas_scene() {
            return f64::from(Self::drag_keys(keys));
        }
        let component = self.viewport_drag.as_ref().map_or(self.component, |drag| drag.component);
        self.layout.snapping().held(component, keys, self.layout.interface())
    }

    pub(crate) fn toggle_snapping(&mut self) {
        if self.canvas_scene() {
            return;
        }
        let mut snapping = self.layout.snapping();
        snapping.on = !snapping.on;
        self.keep_snapping(snapping);
        let move_step = snapping.step(Component::Position, self.layout.interface());
        self.status = if snapping.on { format!("Magnétisme activé · pas de {move_step} m. ⌘ maintenu le suspend, ⇧ l’affine.") } else { "Magnétisme désactivé.".into() };
    }

    fn keep_snapping(&mut self, snapping: Snapping) {
        if let Err(error) = self.layout.set_snapping(snapping) {
            self.status = format!("Ce choix n’a pas pu être gardé. {error}");
        }
    }

    pub(crate) fn finish_snap_step(&mut self, component: Component, text: &str) -> Result<(), String> {
        let step = crate::numbers::evaluate(text).filter(|step| *step > 0.).ok_or("Entrez un pas plus grand que zéro.")?;
        let mut snapping = self.layout.snapping();
        snapping.steps[component.index()] = Some(step);
        self.layout.set_snapping(snapping).map_err(|error| format!("Ce pas n’a pas pu être gardé. {error}"))
    }

    pub(crate) fn snapping_panel(&self, cx: &mut Context<Self>) -> Div {
        let snapping = self.layout.snapping();
        div().flex().flex_wrap().items_center().gap_3().px_2().py_1().bg(rgb(theme::get().chrome)).border_b_1().border_color(rgb(theme::get().border)).children(
            [(Component::Position, "Déplacement", "m"), (Component::Rotation, "Rotation", "°"), (Component::Scale, "Échelle", "%")].map(|(component, label, unit)| {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child(label)
                    .child(div().w(px(64.)).flex().child(self.property_field(
                        InputTarget::SnapStep(component),
                        "",
                        snapping.step(component, self.layout.interface()).to_string(),
                        true,
                        format!("snap:{}", component.key()),
                        cx,
                    )))
                    .child(unit)
            }),
        )
    }

    pub(crate) fn snapping_tip(&self) -> String {
        format!("{} · ⌘ maintenu l’inverse", self.tip("Utiliser le magnétisme", Command::Snap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(command: bool, shift: bool) -> Modifiers {
        let held = if command { crate::keys::COMMAND } else { Modifiers::default() };
        Modifiers { shift, ..held }
    }

    #[test]
    fn the_switch_and_the_held_keys_follow_godot() {
        let mut snapping = Snapping::default();
        let step = |snapping: &Snapping, component, command, shift| snapping.held(component, keys(command, shift), ProfileId::Godot);
        assert_eq!(step(&snapping, Component::Position, false, false), 0.);
        assert_eq!(step(&snapping, Component::Position, false, true), 0.);
        assert_eq!(step(&snapping, Component::Position, true, false), 1.);
        snapping.on = true;
        assert_eq!(step(&snapping, Component::Position, false, false), 1.);
        assert_eq!(step(&snapping, Component::Position, true, false), 0.);
        assert_eq!(step(&snapping, Component::Position, false, true), 0.1);
        assert_eq!(step(&snapping, Component::Rotation, false, true), 5.);
        assert_eq!(step(&snapping, Component::Scale, false, true), 5.);
    }

    #[test]
    fn shift_alone_still_snaps_in_the_workbench() {
        let mut snapping = Snapping::default();
        assert_eq!(snapping.held(Component::Position, keys(false, true), ProfileId::Workbench), 0.25);
        snapping.steps[0] = Some(2.);
        assert_eq!(snapping.held(Component::Position, keys(false, true), ProfileId::Workbench), 2.);
        snapping.steps[0] = Some(0.);
        assert_eq!(snapping.step(Component::Position, ProfileId::Workbench), 0.25, "a broken file does not stop the gestures");
    }
}
