//! The Export panel: the presets on the left, the settings of one on the
//! right, and what to export under them.

use super::{EXPORT, Mode, PREFIX, Preset};
use crate::inspector::InputTarget;
use crate::{Workbench, icons, layout::Panel, theme};
use gpui::{ClickEvent, Context, Div, MouseButton, Stateful, Window, div, prelude::*, px, rgb};

fn note(text: impl Into<gpui::SharedString>) -> Div {
    div().p_2().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child(text.into())
}

impl Workbench {
    pub(super) fn export_search(&self) -> String {
        match &self.number_input {
            Some(input) if input.target == InputTarget::ExportSearch && !input.select_all => input.text.clone(),
            _ => self.exports.search.clone(),
        }
    }

    /// A button with a text. `act` gives the sentence of the status bar when it cannot.
    fn export_button(
        &self,
        label: &str,
        id: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) -> Result<(), String> + 'static,
    ) -> Stateful<Div> {
        let button = if enabled { theme::control(label.to_owned(), false) } else { theme::action(label.to_owned(), false) };
        button.id(id).relative().flex_none().h(theme::tall(22.)).text_size(theme::text(11.)).children(self.property_point(format!("{PREFIX}{id}"), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                if enabled {
                    window.focus(&this.focus, cx);
                    this.number_input = None;
                    if let Err(error) = act(this, window, cx) {
                        this.status = error;
                    }
                    cx.notify();
                }
            }),
        )
    }

    pub(crate) fn export_panel(&self, cx: &mut Context<Self>) -> Div {
        let exports = &self.exports;
        let step = |redo: bool, enabled: bool, cx: &mut Context<Self>| {
            let icon = if redo { format!("{}.mirrored", icons::UNDO) } else { icons::UNDO.to_owned() };
            theme::icon_action(&icon, enabled)
                .id(if redo { "export-redo" } else { "export-undo" })
                .size(theme::tall(24.))
                .relative()
                .tooltip(theme::hint(if redo { "Rétablir dans les préréglages" } else { "Annuler dans les préréglages" }))
                .children(self.property_point(if redo { "export:redo" } else { "export:undo" }.into(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.export_history(redo);
                        cx.notify();
                    }),
                )
        };
        let history = theme::tool_group().child(step(false, !exports.past.is_empty(), cx)).child(step(true, !exports.future.is_empty(), cx)).child(
            theme::icon_quiet(icons::RELOAD).id("export-reload").relative().children(self.point_of("export:reload".into(), cx)).size(theme::tall(24.)).tooltip(theme::hint("Relire export_presets.cfg")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.exports.pending.is_none() {
                        this.list_exports();
                    }
                    cx.notify();
                }),
            ),
        );
        let content = match (&exports.message, exports.preset()) {
            (Some(error), _) => note(error.clone()).text_color(rgb(theme::get().warning)),
            (None, None) if exports.pending.is_some() => div(),
            (None, None) => note("Aucun préréglage. Ajoutez la plateforme où le jeu doit tourner."),
            (None, Some(preset)) => self.preset_view(preset, cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::get().panel))
            // Before the controls inside: they may open a field or start an edit.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.exports.active = true))
            .child(self.pane_header(Panel::Export, "", Some([history, theme::tool_group()]), cx))
            .child(div().flex_1().min_h_0().flex().child(self.preset_list(cx)).child(content.flex_1().min_w_0().h_full()))
            .child(self.value_mouse(cx))
    }

    fn preset_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let exports = &self.exports;
        let adding = exports.adding;
        let any = !exports.presets.is_empty();
        let idle = self.properties.pending_edit.is_none();
        let add = theme::control("Ajouter", adding).gap_1().child(theme::menu_arrow()).relative().h(theme::tall(20.)).px_1().text_size(theme::text(11.)).children(self.property_point("export:add".into(), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.exports.adding = !adding;
                cx.notify();
            }),
        );
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .pb_1()
            .child(add)
            .child(div().flex_1())
            .children(any.then(|| self.project_button(icons::DUPLICATE, "export:copy".into(), "Dupliquer le préréglage", cx, Self::copy_preset)))
            .children(any.then(|| self.project_button(icons::REMOVE, "export:remove".into(), "Supprimer le préréglage", cx, Self::remove_preset)));
        let platforms = exports.platforms.iter().filter(|_| adding).map(|platform| {
            let name = platform.clone();
            theme::control(platform.clone(), false).relative().flex_none().h(theme::tall(20.)).px_1().text_size(theme::text(11.)).children(self.property_point(format!("export:add:{platform}"), cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if idle && let Err(error) = this.add_preset(&name) {
                        this.status = error;
                    }
                    cx.notify();
                }),
            )
        }).collect::<Vec<_>>();
        let rows = exports.presets.iter().enumerate().map(|(index, preset)| {
            let active = index == exports.index;
            div()
                .relative()
                .flex_none()
                .px_2()
                .py_1()
                .rounded(crate::theme::small())
                .cursor_pointer()
                .when(active, |row| row.bg(rgb(theme::get().selected)))
                .hover(|style| style.bg(rgb(theme::get().hover)))
                .children(self.property_point(format!("export:preset:{index}"), cx))
                .child(div().truncate().text_size(theme::text(12.)).text_color(rgb(if active { theme::get().accent_text } else { theme::get().text })).child(preset.name.clone()))
                .child(div().truncate().text_size(theme::text(10.)).text_color(rgb(theme::get().muted)).child(if preset.runnable {
                    format!("{} · lancé depuis Godot", preset.platform)
                } else {
                    preset.platform.clone()
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.number_input = None;
                        if this.properties.pending_edit.is_none() && this.exports.pending.is_none() {
                            this.choose_preset(index);
                        }
                        cx.notify();
                    }),
                )
        });
        div()
            .id("export-presets")
            .w(px(180.))
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .track_scroll(&exports.lists)
            .p_1()
            .flex()
            .flex_col()
            .gap_1()
            .border_r_1()
            .border_color(rgb(theme::get().border))
            .child(bar)
            .children(adding.then(|| div().flex().flex_none().flex_wrap().gap_1().pb_1().children(platforms)))
            .children(rows)
    }

    fn preset_view(&self, preset: &Preset, cx: &mut Context<Self>) -> Div {
        let exports = &self.exports;
        let editable = self.properties.pending_edit.is_none();
        let clear = (!exports.search.is_empty()).then(|| {
            theme::icon_quiet(icons::CLOSE).id("export-search-clear").relative().children(self.point_of("export:search:clear".into(), cx)).size(theme::tall(20.)).tooltip(theme::hint("Vider la recherche")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.exports.search.clear();
                    this.number_input = None;
                    cx.notify();
                }),
            )
        });
        let toggle = theme::control("Avancés", exports.advanced)
            .id("export-advanced")
            .h(theme::tall(20.))
            .px_1()
            .relative()
            .text_size(theme::text(11.))
            .tooltip(theme::hint("Montrer aussi les réglages avancés"))
            .children(self.property_point("export:advanced".into(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.exports.advanced = !this.exports.advanced;
                    cx.notify();
                }),
            );
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .p_1()
            .child(self.property_field(InputTarget::ExportSearch, "Rechercher", exports.search.clone(), editable, "export:search".into(), cx))
            .children(clear)
            .child(toggle);
        let mut rows = div().id("export-settings").flex_1().min_h_0().overflow_y_scroll().track_scroll(&exports.rows).p_1().flex().flex_col().gap_1();
        let shown = self.export_rows();
        if shown.is_empty() && !exports.properties.is_empty() {
            rows = rows.child(note("Aucun réglage trouvé."));
        }
        let mut heading = String::new();
        for (index, (depth, property)) in shown.into_iter().enumerate() {
            if depth == 0 && property.group != heading {
                heading.clone_from(&property.group);
                rows = rows.children((!heading.is_empty()).then(|| {
                    div().flex_none().px_1().pt_1().text_size(theme::text(10.)).text_color(rgb(theme::get().disabled)).child(heading.clone())
                }));
            }
            let row = self.property_row(EXPORT, index, depth, property, cx).flex_none();
            rows = rows.child(if property.name == "export:export_path" {
                let choose = theme::icon_action("Folder", editable).id("export-path").relative().children(self.point_of("export:path:choose".into(), cx)).size(theme::tall(20.)).flex_none().tooltip(theme::hint("Choisir le fichier exporté")).on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.number_input = None;
                        this.choose_export_path(None, window, cx);
                        cx.notify();
                    },
                ));
                div().flex_none().flex().items_center().child(row.flex_1().min_w_0()).child(choose)
            } else {
                row
            });
        }
        div().flex().flex_col().child(bar).child(rows).children(self.template_note(preset, cx)).child(self.export_bar(preset, cx))
    }

    /// What to do when Godot has no template for the platform.
    fn template_note(&self, preset: &Preset, cx: &mut Context<Self>) -> Option<Div> {
        if preset.missing.is_empty() {
            return None;
        }
        let idle = !self.exports.working();
        let page = format!("https://godotengine.org/download/archive/{}/", preset.version.trim_end_matches(".mono").replace(".stable", "-stable"));
        Some(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_1()
                .p_2()
                .border_t_1()
                .border_color(rgb(theme::get().border))
                .text_size(theme::text(11.))
                .child(div().text_color(rgb(theme::get().warning)).child(format!(
                    "Il manque les modèles d’export de Godot {}. Sans eux, seul le pack s’exporte.",
                    preset.version
                )))
                .child(self.export_button("Page de téléchargement", "download", true, cx, move |_, _, cx| {
                    cx.open_url(&page);
                    Ok(())
                }))
                .child(self.export_button("Installer un fichier .tpz…", "install", idle, cx, |this, window, cx| {
                    this.choose_templates(window, cx);
                    Ok(())
                })),
        )
    }

    fn export_bar(&self, preset: &Preset, cx: &mut Context<Self>) -> Div {
        let working = self.exports.working();
        let idle = !working && preset.known && self.properties.pending_edit.is_none();
        let ready = |mode: Mode| idle && !preset.missing.iter().any(|missing| missing == mode.template());
        let bar = div().flex().flex_none().flex_wrap().items_center().gap_1().p_1().border_t_1().border_color(rgb(theme::get().border));
        if working {
            return bar
                .child(div().px_1().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child(self.status.clone()))
                .child(div().flex_1())
                .child(self.export_button("Arrêter", "stop", true, cx, |this, _, _| {
                    this.stop_export();
                    Ok(())
                }));
        }
        bar.child(self.export_button("Exporter le jeu", "release", ready(Mode::Release), cx, |this, window, cx| this.export(Mode::Release, window, cx)))
            .child(self.export_button("Avec débogage", "debug", ready(Mode::Debug), cx, |this, window, cx| this.export(Mode::Debug, window, cx)))
            .child(self.export_button("Pack seul (.pck)", "pack", idle, cx, |this, window, cx| this.export(Mode::Pack, window, cx)))
            .children(self.exports.exported.clone().map(|path| {
                self.export_button("Montrer dans le Finder", "reveal", true, cx, move |_, _, cx| {
                    if crate::windowless() {
                        return Err("Pas de Finder sans fenêtre.".into());
                    }
                    cx.reveal_path(&path);
                    Ok(())
                })
            }))
    }

    /// Puts the row of a setting at the top of the panel, for the tests.
    pub(crate) fn scroll_to_export(&self, name: &str) {
        let (mut heading, mut place) = ("", 0);
        for (depth, property) in self.export_rows() {
            if depth == 0 && property.group != heading {
                heading = &property.group;
                place += usize::from(!heading.is_empty());
            }
            if property.name.strip_prefix(PREFIX) == Some(name) {
                self.exports.rows.scroll_to_top_of_item(place);
                return;
            }
            place += 1;
        }
        panic!("{name} is not listed");
    }
}
