//! Snapping in the 2D view, with Godot's switches and steps: a grid, the sides
//! of the other nodes, steps of rotation and of scale. ⌘ turns the smart snap
//! and the rotation steps the other way during a gesture. In the Workbench
//! interface, ⇧ alone also follows the grid and the steps, as it always did.

use crate::commands::ProfileId;
use crate::inspector::InputTarget;
use crate::{Workbench, theme};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

/// The switches of Godot's snapping menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Switch {
    Smart,
    Grid,
    Rotation,
    Scale,
    Relative,
    Pixel,
    Parent,
    Anchors,
    Others,
}

/// The fields of Godot's « Configure Snap ».
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    OffsetX,
    OffsetY,
    StepX,
    StepY,
    PrimaryX,
    PrimaryY,
    RotationOffset,
    RotationStep,
    ScaleStep,
}

/// When the grid shows.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GridShown {
    Always,
    #[default]
    Snapping,
    Never,
}

/// What the user chose, with Godot's values until then.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct CanvasSnapping {
    pub smart: bool,
    pub grid: bool,
    pub shown: GridShown,
    rotation: bool,
    scale: bool,
    relative: bool,
    /// Godot rounds to the pixel. The Workbench interface does not, until asked.
    pixel: Option<bool>,
    parent: bool,
    anchors: bool,
    others: bool,
    offset: [f64; 2],
    step: [f64; 2],
    primary: [f64; 2],
    rotation_offset: f64,
    rotation_step: f64,
    scale_step: f64,
}

impl Default for CanvasSnapping {
    fn default() -> Self {
        Self {
            smart: false,
            grid: false,
            shown: GridShown::default(),
            rotation: false,
            scale: false,
            relative: false,
            pixel: None,
            parent: true,
            anchors: true,
            others: true,
            offset: [0.; 2],
            step: [8.; 2],
            primary: [8.; 2],
            rotation_offset: 0.,
            rotation_step: 15.,
            scale_step: 0.1,
        }
    }
}

impl CanvasSnapping {
    fn on(&self, switch: Switch, interface: ProfileId) -> bool {
        match switch {
            Switch::Smart => self.smart,
            Switch::Grid => self.grid,
            Switch::Rotation => self.rotation,
            Switch::Scale => self.scale,
            Switch::Relative => self.relative,
            Switch::Pixel => self.pixel.unwrap_or(interface == ProfileId::Godot),
            Switch::Parent => self.parent,
            Switch::Anchors => self.anchors,
            Switch::Others => self.others,
        }
    }

    fn turn(&mut self, switch: Switch, interface: ProfileId) {
        let on = !self.on(switch, interface);
        match switch {
            Switch::Smart => self.smart = on,
            Switch::Grid => self.grid = on,
            Switch::Rotation => self.rotation = on,
            Switch::Scale => self.scale = on,
            Switch::Relative => self.relative = on,
            Switch::Pixel => self.pixel = Some(on),
            Switch::Parent => self.parent = on,
            Switch::Anchors => self.anchors = on,
            Switch::Others => self.others = on,
        }
    }

    fn field(&mut self, field: Field) -> &mut f64 {
        match field {
            Field::OffsetX => &mut self.offset[0],
            Field::OffsetY => &mut self.offset[1],
            Field::StepX => &mut self.step[0],
            Field::StepY => &mut self.step[1],
            Field::PrimaryX => &mut self.primary[0],
            Field::PrimaryY => &mut self.primary[1],
            Field::RotationOffset => &mut self.rotation_offset,
            Field::RotationStep => &mut self.rotation_step,
            Field::ScaleStep => &mut self.scale_step,
        }
    }

    /// A value typed in a field, or why Godot's dialog would not take it.
    fn set(&mut self, field: Field, value: f64) -> Result<(), String> {
        let least = match field {
            Field::StepX | Field::StepY | Field::PrimaryX | Field::PrimaryY => 1.,
            Field::ScaleStep => 0.01,
            Field::RotationStep => 0.,
            _ => f64::MIN,
        };
        if !value.is_finite() || value < least {
            return Err(format!("Entrez une valeur d’au moins {least}."));
        }
        *self.field(field) = if matches!(field, Field::PrimaryX | Field::PrimaryY) { value.round() } else { value };
        Ok(())
    }

    pub fn grid_visible(&self) -> bool {
        match self.shown {
            GridShown::Always => true,
            GridShown::Snapping => self.grid,
            GridShown::Never => false,
        }
    }

    /// Godot's « Toggle Grid »: the least of its three choices that changes the view.
    fn toggle_grid_shown(&mut self) {
        self.shown = match (self.grid_visible(), self.grid) {
            (true, true) => GridShown::Never,
            (true, false) | (false, true) => GridShown::Snapping,
            (false, false) => GridShown::Always,
        };
    }
}

impl Workbench {
    pub(crate) fn send_canvas_snapping(&mut self) {
        let interface = self.layout.interface();
        let snapping = self.layout.canvas_snapping();
        let mut payload = serde_json::to_value(snapping).expect("numbers and switches");
        payload["pixel"] = snapping.on(Switch::Pixel, interface).into();
        payload["region"] = self.resizes_region.into();
        payload["visible"] = snapping.grid_visible().into();
        // ⇧ keeps one axis in Godot, and snaps in the Workbench.
        payload["godot"] = (interface == ProfileId::Godot).into();
        self.send(&format!("canvas_snap {payload}"));
    }

    fn keep_canvas_snapping(&mut self, snapping: CanvasSnapping) -> Result<(), String> {
        let kept = self.layout.set_canvas_snapping(snapping);
        self.send_canvas_snapping();
        kept.map_err(|error| format!("Ce choix n’a pas pu être gardé. {error}"))
    }

    pub(crate) fn turn_canvas_snapping(&mut self, switch: Switch) {
        let mut snapping = self.layout.canvas_snapping();
        snapping.turn(switch, self.layout.interface());
        let result = self.keep_canvas_snapping(snapping);
        self.status = result.err().unwrap_or_else(|| {
            let on = snapping.on(switch, self.layout.interface());
            match (switch, on) {
                (Switch::Grid, true) => format!("Magnétisme de la grille activé · {} × {} px.", snapping.step[0], snapping.step[1]),
                (Switch::Grid, false) => "Magnétisme de la grille désactivé.".into(),
                (Switch::Smart, true) => "Magnétisme intelligent activé. ⌘ maintenu le suspend.".into(),
                (Switch::Smart, false) => "Magnétisme intelligent désactivé.".into(),
                _ => String::new(),
            }
        });
    }

    pub(crate) fn toggle_canvas_grid(&mut self) {
        let mut snapping = self.layout.canvas_snapping();
        snapping.toggle_grid_shown();
        if let Err(error) = self.keep_canvas_snapping(snapping) {
            self.status = error;
        }
    }

    pub(crate) fn finish_canvas_snap(&mut self, field: Field, text: &str) -> Result<(), String> {
        let value = crate::numbers::evaluate(text).ok_or("Entrez une valeur numérique valide.")?;
        let mut snapping = self.layout.canvas_snapping();
        snapping.set(field, value)?;
        self.keep_canvas_snapping(snapping)
    }

    /// The switches and the steps, under the toolbar.
    pub(crate) fn canvas_snapping_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let interface = self.layout.interface();
        let snapping = self.layout.canvas_snapping();
        let row = || div().flex().flex_wrap().items_center().gap_x_3().gap_y_1();
        let mut switch = |(switch, label): (Switch, &'static str)| {
            theme::control(label, snapping.on(switch, interface))
                .id(label)
                .relative()
                .children(self.point_of(format!("canvas-snap:{switch:?}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.turn_canvas_snapping(switch);
                        cx.notify();
                    }),
                )
        };
        // Godot's menu, then the ones of its « Smart Snapping » submenu.
        let own: Vec<_> = [(Switch::Rotation, "Aimanter la rotation"), (Switch::Scale, "Aimanter l’échelle"), (Switch::Relative, "Aimantation relative"), (Switch::Pixel, "Aimanter au pixel")].map(&mut switch).into_iter().collect();
        let smart: Vec<_> = [(Switch::Parent, "Parent"), (Switch::Anchors, "Ancres du nœud"), (Switch::Others, "Autres nœuds")].map(&mut switch).into_iter().collect();
        let fields: Vec<_> = [
            ("Décalage", &[Field::OffsetX, Field::OffsetY][..], "px"),
            ("Pas", &[Field::StepX, Field::StepY], "px"),
            ("Ligne forte toutes les", &[Field::PrimaryX, Field::PrimaryY], ""),
            ("Décalage de rotation", &[Field::RotationOffset], "°"),
            ("Rotation", &[Field::RotationStep], "°"),
            ("Échelle", &[Field::ScaleStep], ""),
        ]
        .into_iter()
        .map(|(label, fields, unit)| {
            let inputs: Vec<_> = fields
                .iter()
                .map(|field| {
                    let value = *snapping.clone().field(*field);
                    div().relative().w(px(48.)).flex().children(self.point_of(format!("canvas-snap:{field:?}"), cx)).child(self.property_field(InputTarget::CanvasSnap(*field), "", value.to_string(), true, format!("canvas-snap:{field:?}"), cx))
                })
                .collect();
            div().flex().items_center().gap_1().text_color(rgb(palette.muted)).child(label).children(inputs).child(unit)
        })
        .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .px_2()
            .py_1()
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .text_size(theme::text(11.))
            .child(row().children(own))
            .child(row().child(div().text_color(rgb(palette.muted)).child("Magnétisme intelligent :")).children(smart))
            .child(row().children(fields))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_shows_as_in_godot() {
        let mut snapping = CanvasSnapping::default();
        assert!(!snapping.grid_visible());
        snapping.toggle_grid_shown();
        assert!(snapping.grid_visible() && snapping.shown == GridShown::Always);
        snapping.toggle_grid_shown();
        assert!(!snapping.grid_visible());
        snapping.grid = true;
        assert!(snapping.grid_visible(), "it shows while it snaps");
        snapping.toggle_grid_shown();
        assert!(!snapping.grid_visible());
        snapping.toggle_grid_shown();
        assert!(snapping.shown == GridShown::Snapping && snapping.grid_visible());
    }

    #[test]
    fn fields_refuse_what_would_stop_a_gesture() {
        let mut snapping = CanvasSnapping::default();
        assert!(snapping.set(Field::StepX, 0.).is_err() && snapping.set(Field::ScaleStep, 0.).is_err());
        assert!(snapping.set(Field::RotationOffset, -30.).is_ok() && snapping.set(Field::StepX, 16.).is_ok());
        assert_eq!((snapping.step, snapping.rotation_offset), ([16., 8.], -30.));
    }

    #[test]
    fn only_godots_interface_rounds_to_the_pixel_at_first() {
        let mut snapping = CanvasSnapping::default();
        assert!(snapping.on(Switch::Pixel, ProfileId::Godot) && !snapping.on(Switch::Pixel, ProfileId::Workbench));
        snapping.turn(Switch::Pixel, ProfileId::Godot);
        assert!(!snapping.on(Switch::Pixel, ProfileId::Godot));
        // A file of an older version has none of these.
        assert_eq!(serde_json::from_str::<CanvasSnapping>("{}").unwrap(), CanvasSnapping::default());
    }
}
