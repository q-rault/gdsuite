use crate::{Workbench, theme, transform::Component};
use gpui::{Context, Div, MouseButton, div, prelude::*, rgb};

// The IDs are Godot's Control.LayoutPreset values.
const ALIGN: [(u8, &str); 9] = [
    (0, "Haut gauche"),
    (5, "Haut centré"),
    (1, "Haut droite"),
    (4, "Gauche centrée"),
    (8, "Centré"),
    (6, "Droite centrée"),
    (2, "Bas gauche"),
    (7, "Bas centré"),
    (3, "Bas droite"),
];
const STRETCH: [(u8, &str); 7] = [
    (9, "Bord gauche"),
    (10, "Bord haut"),
    (11, "Bord droit"),
    (12, "Bord bas"),
    (13, "Centre vertical"),
    (14, "Centre horizontal"),
    (15, "Plein cadre"),
];

impl Workbench {
    /// Whether the handles around a sprite change its region, for one that has a region.
    pub(super) fn region_control(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let on = |name: &str| self.find_property(name).is_some_and(|property| property.value.as_bool() == Some(true));
        (self.canvas_scene() && !self.painting() && self.component == Component::Position && on("region_enabled")).then(|| {
            theme::icon_control("KeepAspect", self.resizes_region)
                .id("resize-region")
                .relative()
                .children(self.point_of("canvas:region".into(), cx))
                .tooltip(theme::hint("Les poignées changent la région de l’image, au lieu de l’échelle"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.resizes_region = !this.resizes_region;
                        this.send_canvas_snapping();
                        cx.notify();
                    }),
                )
        })
    }

    pub(super) fn canvas_presets_panel(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_2()
            .bg(rgb(theme::get().chrome))
            .child(self.canvas_preset_group("Aligner", &ALIGN, cx))
            .child(self.canvas_preset_group("Étirer", &STRETCH, cx))
    }

    fn canvas_preset_group(
        &self,
        label: &'static str,
        presets: &[(u8, &'static str)],
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child(label),
            )
            .children(presets.iter().map(|&(preset, name)| {
                theme::quiet(name)
                    .id(("layout-preset", usize::from(preset)))
                    .relative()
                    .children(self.point_of(format!("canvas-layout:{preset}"), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.apply_canvas_preset(preset) {
                                this.status = error;
                            }
                            cx.notify();
                        }),
                    )
            }))
    }
}
