//! The preview sun and environment of the 3D views, with Godot's settings: they light a
//! scene that has no light or no sky of its own. `preview/daylight.gd` makes them.

use crate::commands::Command;
use crate::inspector::InputTarget;
use crate::messages::Flow;
use crate::{Workbench, optics, theme};
use gpui::{Context, Div, MouseButton, SharedString, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Daylight {
    pub sun: bool,
    pub environment: bool,
    /// The height of the sun above the horizon, and its direction from the north.
    altitude: f64,
    azimuth: f64,
    sun_color: [f64; 3],
    sun_energy: f64,
    shadow: f64,
    sky: [f64; 3],
    ground: [f64; 3],
    energy: f64,
    glow: bool,
    tonemap: bool,
    ao: bool,
    gi: bool,
}

/// Godot's own values.
impl Default for Daylight {
    fn default() -> Self {
        Self {
            sun: true,
            environment: true,
            altitude: 60.,
            azimuth: 30.,
            sun_color: [1.; 3],
            sun_energy: 1.,
            shadow: 100.,
            sky: [0.385, 0.454, 0.55],
            ground: [0.2, 0.169, 0.133],
            energy: 1.,
            glow: true,
            tonemap: false,
            ao: false,
            gi: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Altitude,
    Azimuth,
    SunColor,
    SunEnergy,
    Shadow,
    Sky,
    Ground,
    Energy,
}

impl Field {
    const SUN: [Self; 5] = [Self::Altitude, Self::Azimuth, Self::SunColor, Self::SunEnergy, Self::Shadow];
    const ENVIRONMENT: [Self; 3] = [Self::Sky, Self::Ground, Self::Energy];

    pub fn is_color(self) -> bool {
        matches!(self, Self::SunColor | Self::Sky | Self::Ground)
    }

    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Altitude => ("Hauteur", "°"),
            Self::Azimuth => ("Direction", "°"),
            Self::SunColor => ("Couleur", ""),
            Self::SunEnergy | Self::Energy => ("Énergie", ""),
            Self::Shadow => ("Ombres", "m"),
            Self::Sky => ("Ciel", ""),
            Self::Ground => ("Sol", ""),
        }
    }
}

/// The boxes of the environment: their name, whether each is on, and how to turn it.
type Switch = (&'static str, fn(&Daylight) -> bool, fn(&mut Daylight));
const SWITCHES: [Switch; 4] = [
    ("Lueur", |light| light.glow, |light| light.glow ^= true),
    ("Tonalité filmique", |light| light.tonemap, |light| light.tonemap ^= true),
    ("Occlusion ambiante", |light| light.ao, |light| light.ao ^= true),
    ("Éclairage global", |light| light.gi, |light| light.gi ^= true),
];

impl Daylight {
    fn color(&self, field: Field) -> Option<[f64; 3]> {
        match field {
            Field::SunColor => Some(self.sun_color),
            Field::Sky => Some(self.sky),
            Field::Ground => Some(self.ground),
            _ => None,
        }
    }

    fn text(&self, field: Field) -> String {
        match field {
            Field::Altitude => self.altitude.to_string(),
            Field::Azimuth => self.azimuth.to_string(),
            Field::SunEnergy => self.sun_energy.to_string(),
            Field::Shadow => self.shadow.to_string(),
            Field::Energy => self.energy.to_string(),
            color => format!("#{:06X}", swatch(self.color(color).unwrap_or_default())),
        }
    }

    /// The settings with one field typed in, within the bounds of Godot's own.
    fn with(mut self, field: Field, text: &str) -> Result<Self, String> {
        if let Some([r, g, b]) = self.color(field) {
            let current = optics::PropertyValue::Color([r, g, b, 1.]);
            let Some(optics::PropertyValue::Color([r, g, b, _])) = current.parse(text) else {
                return Err("Entrez une couleur comme #FFE0B0.".into());
            };
            *match field {
                Field::SunColor => &mut self.sun_color,
                Field::Sky => &mut self.sky,
                _ => &mut self.ground,
            } = [r, g, b];
            return Ok(self);
        }
        let value = crate::numbers::evaluate(text).filter(|value| value.is_finite()).ok_or("Entrez une valeur numérique valide.")?;
        match field {
            Field::Altitude => self.altitude = value.clamp(-90., 90.),
            Field::Azimuth => self.azimuth = value.rem_euclid(360.),
            Field::SunEnergy => self.sun_energy = value.clamp(0., 64.),
            Field::Shadow => self.shadow = value.clamp(1., 8192.),
            _ => self.energy = value.clamp(0., 64.),
        }
        Ok(self)
    }
}

fn swatch([r, g, b]: [f64; 3]) -> u32 {
    optics::color_swatch([r, g, b, 1.])
}

impl Workbench {
    fn has_class(&self, class: &str) -> bool {
        self.nodes.iter().any(|row| row.class == class)
    }

    /// Whether the scene lights itself: its light, then its environment.
    fn lit_by_scene(&self) -> [bool; 2] {
        [self.has_class("DirectionalLight3D"), self.has_class("WorldEnvironment")]
    }

    pub(crate) fn send_daylight(&mut self) {
        let light = serde_json::to_string(&self.layout.daylight()).unwrap_or_default();
        self.send(&format!("daylight {light}"));
    }

    pub(crate) fn change_daylight(&mut self, change: impl FnOnce(&mut Daylight)) {
        let mut light = self.layout.daylight();
        change(&mut light);
        if let Err(error) = self.layout.set_daylight(light) {
            self.status = format!("Ce choix n’a pas pu être gardé. {error}");
        }
        self.send_daylight();
    }

    /// Turns the sun or the environment on and off. The scene's own come first.
    pub(crate) fn toggle_daylight(&mut self, sun: bool) {
        if self.canvas_scene() {
            return;
        }
        let [light, environment] = self.lit_by_scene();
        if sun && light {
            self.status = "La scène contient un DirectionalLight3D : le soleil d’aperçu est désactivé.".into();
        } else if !sun && environment {
            self.status = "La scène contient un WorldEnvironment : l’environnement d’aperçu est désactivé.".into();
        } else {
            self.change_daylight(|light| if sun { light.sun ^= true } else { light.environment ^= true });
        }
    }

    pub(crate) fn finish_daylight(&mut self, field: Field, text: &str) -> Result<(), String> {
        let light = self.layout.daylight().with(field, text)?;
        self.change_daylight(|current| *current = light);
        Ok(())
    }

    /// Asks Godot for the nodes that light the view the same way, to paste them.
    fn add_daylight(&mut self, sun: bool, environment: bool) {
        if self.busy() {
            return;
        }
        self.number_input = None;
        self.send(&format!("daylight_nodes {} {}", u8::from(sun), u8::from(environment)));
    }

    pub(crate) fn on_daylight_nodes(&mut self, text: &str, cx: &mut Context<Self>) -> Flow {
        if self.busy() {
            return Flow::Break(None);
        }
        let roots: Vec<String> = ["DirectionalLight3D", "WorldEnvironment"].into_iter().filter(|class| text.contains(&format!("type=\"{class}\""))).map(str::to_owned).collect();
        let scene = format!("res://{}", self.scene);
        let result = crate::document::Clip::new(text, &roots)
            .and_then(|clip| self.document.paste(&clip, &scene, crate::document::Place::Under("."), &self.selected_paths, &self.live_paths()))
            .and_then(|change| self.stage_edit(change));
        if let Err(error) = result {
            assert!(self.verify.is_none(), "daylight was not added: {error}");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    /// The three buttons of Godot's toolbar: the sun, the environment, their settings.
    pub(crate) fn daylight_buttons(&self, cx: &mut Context<Self>) -> [gpui::Stateful<Div>; 3] {
        let light = self.layout.daylight();
        let [lit, sky] = self.lit_by_scene();
        [
            ("PreviewSun", Command::PreviewSun, light.sun && !lit, lit.then_some("La scène contient un DirectionalLight3D : aperçu désactivé.")),
            ("PreviewEnvironment", Command::PreviewEnvironment, light.environment && !sky, sky.then_some("La scène contient un WorldEnvironment : aperçu désactivé.")),
            (crate::icons::MORE, Command::DaylightSettings, self.daylight_shown, None),
        ]
        .map(|(icon, command, on, state)| {
            let tip = self.tip(&command.label(), command);
            theme::icon_control(icon, on)
                .id(SharedString::from(format!("daylight:{icon}")))
                .relative()
                .children(self.point_of(format!("daylight:{command:?}"), cx))
                .tooltip(theme::hint(state.map_or(tip, str::to_owned)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                    this.run_command(command, window, cx);
                    cx.notify();
                }))
        })
    }

    fn daylight_field(&self, light: &Daylight, field: Field, cx: &mut Context<Self>) -> Div {
        let (label, unit) = field.label();
        let color = light.color(field).map(|color| div().size(px(14.)).flex_none().rounded(theme::small()).border_1().border_color(rgb(theme::get().border)).bg(rgb(swatch(color))));
        div().flex().items_center().gap_1().child(label).children(color).child(div().w(px(if field.is_color() { 72. } else { 52. })).flex().child(self.property_field(
            InputTarget::Daylight(field),
            "",
            light.text(field),
            true,
            format!("daylight:{field:?}"),
            cx,
        ))).child(unit)
    }

    /// A line of the panel: its fields, or why the preview is off.
    fn daylight_line(&self, sun: bool, on: bool, taken: bool, fields: Vec<gpui::AnyElement>, cx: &mut Context<Self>) -> Div {
        let (title, class) = if sun { ("Soleil", "DirectionalLight3D") } else { ("Environnement", "WorldEnvironment") };
        let line = div().flex().flex_wrap().items_center().gap_3().px_2().py_1().child(div().w(px(96.)).text_color(rgb(theme::get().text)).child(title));
        if taken {
            return line.child(format!("La scène contient un {class} : aperçu désactivé."));
        }
        if !on {
            return line.child("Aperçu désactivé.");
        }
        line.children(fields).child(
            theme::control("Ajouter à la scène", !self.busy())
                .id(class)
                .relative()
                .children(self.point_of(format!("daylight:add:{class}"), cx))
                .tooltip(theme::hint(format!("Ajoute un {class} avec ces réglages.\n⇧ clic ajoute aussi l’autre")))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let [light, environment] = this.lit_by_scene();
                    let both = event.modifiers.shift;
                    this.add_daylight((sun || both) && !light, (!sun || both) && !environment);
                    cx.notify();
                })),
        )
    }

    pub(crate) fn daylight_panel(&self, cx: &mut Context<Self>) -> Div {
        let light = self.layout.daylight();
        let [lit, sky] = self.lit_by_scene();
        let sun_fields = Field::SUN.map(|field| self.daylight_field(&light, field, cx).into_any_element()).into();
        let mut fields: Vec<_> = Field::ENVIRONMENT.map(|field| self.daylight_field(&light, field, cx).into_any_element()).into();
        fields.extend(SWITCHES.map(|(label, on, turn)| {
            theme::control(label, on(&light)).id(label).relative().children(self.point_of(format!("daylight:{label}"), cx)).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.change_daylight(turn);
                cx.notify();
            })).into_any_element()
        }));
        div().relative().children(self.point_of("daylight-panel".into(), cx)).bg(rgb(theme::get().chrome)).border_b_1().border_color(rgb(theme::get().border)).text_size(theme::text(11.)).text_color(rgb(theme::get().muted))
            .child(self.daylight_line(true, light.sun, lit, sun_fields, cx))
            .child(self.daylight_line(false, light.environment, sky, fields, cx))
            .children((light != Daylight { sun: light.sun, environment: light.environment, ..Daylight::default() }).then(|| {
                div().flex().px_2().pb_1().child(theme::control("Valeurs par défaut", true).id("daylight-default").relative().children(self.point_of("daylight:default".into(), cx)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.number_input = None;
                    this.change_daylight(|light| *light = Daylight { sun: light.sun, environment: light.environment, ..Daylight::default() });
                    cx.notify();
                })))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_stay_within_what_godot_takes() {
        let light = Daylight::default();
        assert_eq!(light.with(Field::Altitude, "120").unwrap().altitude, 90.);
        assert_eq!(light.with(Field::Azimuth, "-30").unwrap().azimuth, 330.);
        assert_eq!(light.with(Field::SunColor, "#FF8000").unwrap().text(Field::SunColor), "#FF8000");
        assert!(light.with(Field::Sky, "bleu").is_err() && light.with(Field::Energy, "x").is_err());
        assert_eq!(light.text(Field::SunColor), "#FFFFFF");
        assert_eq!(serde_json::from_str::<Daylight>("{\"sun\": false}").unwrap(), Daylight { sun: false, ..light }, "an older file keeps the rest");
    }
}
