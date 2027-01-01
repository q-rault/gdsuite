//! The window: its panels and how they are laid out.

use crate::*;

mod toolbar;
mod tree;
mod viewport;

pub(crate) use tree::node_color;

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.workspace_controls.width = f32::from(window.viewport_size().width) - 8.;
        self.refresh_menus(cx);
        self.time_held(cx);
        self.follow_selected_code();
        self.follow_script_panels(cx);
        if std::mem::take(&mut self.external.look_again) {
            self.check_external(window, cx);
        }
        self.sync_script_components(window, cx);
        self.uncover_cursor(cx);
        self.schedule_script_analysis(window, cx);
        self.request_previews();
        self.follow_project();
        self.follow_import();
        self.follow_audio();
        self.follow_export(cx);
        self.follow_find_files(cx);
        self.follow_node_renames(cx);
        self.follow_close(window, cx);
        self.follow_classes(cx);
        self.follow_tile_set();
        self.follow_sprites();
        self.follow_comparison(cx);
        self.follow_proposal(cx);
        self.follow_batch(cx);
        self.follow_node_classes();
        if std::mem::take(&mut self.naming_scene) {
            self.ask_save_as(cx);
        }
        self.drop_menus();
        self.uncover_view();
        // Shortcuts work from launch, before any click gives the window focus.
        if window.focused(cx).is_none() || (self.external.asked.is_some() || self.node_classes.dialog.is_some() || self.sprites.cutter.is_some() || self.tree_tools.renaming.is_some()) && !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let mut key_context = gpui::KeyContext::default();
        key_context.add(commands::CONTEXT);
        if self.panel_shown(Panel::Script) || self.panel_shown(Panel::Shader) {
            key_context.add("scripts");
        }
        if self.panel_shown(Panel::Animation) {
            key_context.add("animation");
        }
        let godot = theme::godot();
        // The help of the search takes the place of the pointer's in a narrow window.
        let searching = self.command_search.is_some() && window.viewport_size().width < px(1000.);
        // The gaps and the margins are parts of this size.
        window.set_rem_size(px(16. * theme::density().scale()));
        if self.typing() {
            key_context.add("typing");
        }
        let gate = Self::mouse_gate(cx);
        let root = div()
            .key_context(key_context)
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme::get().window))
            .text_color(rgb(theme::get().text))
            .text_size(theme::text(if godot { 14. } else { theme::style().text }))
            .when_some(if godot { Some(godot::FONT) } else { theme::style().font }, |window, font| window.font_family(font))
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, action: &commands::RunCommand, window, cx| {
                this.run_command(action.0, window, cx)
            }))
            // A click outside the script's text ends its editing; a click in it starts it again.
            .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                if this.workspace_controls.pressed(event.position) {
                    cx.notify();
                }
                this.script.editing = false;
                this.script.prompt_active = false;
                this.project.leave();
                this.imports.leave();
                this.exports.leave();
                this.audio.leave();
                this.script.close_menu();
                this.leave_filter();
                this.files.moves.leave();
                this.tile_sets.active = false;
                this.sprites.active = false;
                // The editor takes the focus back if the click is in it.
                if this.script_component_focused(window, cx) {
                    window.focus(&this.focus, cx);
                }
            }))
            // A click outside the open menu closes it.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.files.menu.take().is_some() | this.context_menu.take().is_some() | this.script.trail.take().is_some() | this.workspace_controls.types.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.release_row();
                this.finish_layout_resize(cx);
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.release_row();
                this.finish_layout_resize(cx);
            }))
            .on_modifiers_changed(cx.listener(|this, event: &gpui::ModifiersChangedEvent, window, cx| {
                if this.capture_modifiers(event.modifiers) || this.turn_vertex_snap(event.modifiers, window) {
                    cx.notify();
                }
            }))
            .capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                if this.take_key_up(event) {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, window, cx| {
                if event.keystroke.key == "b" && this.release_vertex_snap(window) {
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if this.external_key(key) || this.create_key(key, cx) || this.cutter_key(key, cx) || this.batch_rename_key(key, cx) || this.capture_key(key) {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let native_script = this.script.open.as_ref().is_some_and(|open| open.component.is_some());
                if !native_script && this.script_prompt_key(key, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if !native_script && this.script_key(key, window, cx) {
                    cx.notify();
                    return;
                }
                if this.command_search_key(key, window, cx) {
                    cx.notify();
                    return;
                }
                if this.modal_key(key) {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.script.close_menu() {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && (this.script.trail.take().is_some() || this.workspace_controls.types.take().is_some()) {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.header_menu.take().is_some() {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && (this.context_menu.take().is_some() || this.files.menu.take().is_some()) {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && (this.cancel_curve_drag() || this.cancel_ramp_drag() || this.cancel_value_drag() || this.cancel_fader()) {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.tree_dragging && cx.stop_active_drag(window) {
                    this.tree_dragging = false;
                    this.status = "Déplacement du nœud annulé.".into();
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.cancel_moving() {
                    cx.stop_active_drag(window);
                    cx.notify();
                    return;
                }
                if this.layout_key(key, cx) {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && (this.viewport_drag.is_some() || this.vertex_snap.is_some()) {
                    this.finish_pointer(None);
                    this.release_vertex_snap(window);
                    cx.notify();
                    return;
                }
                if this.rename_key(key, cx) {
                    cx.notify();
                    return;
                }
                if this.number_key(key, cx) {
                    this.open_created_file(cx);
                    cx.notify();
                    return;
                }
                if this.cells_key(key) || this.sprite_key(key, cx) {
                    cx.notify();
                    return;
                }
                if key.key == "r" && key.modifiers.control && !key.modifiers.platform && this.restart_particles() {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.canvas_presets {
                    this.canvas_presets = false;
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.daylight_shown {
                    this.daylight_shown = false;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.snapping_shown {
                    this.snapping_shown = false;
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.cancel_placement() {
                    cx.notify();
                    return;
                }
                if key.key == "escape" && this.camera_view.is_some() {
                    this.leave_camera_view();
                    return;
                }
                if key.key == "escape" && !this.selected_paths.is_empty() {
                    this.select("", false);
                    cx.notify();
                    return;
                }
                if this.hold_vertex_snap(event, window) {
                    cx.notify();
                }
            }))
            .child(match &self.command_search {
                Some(search) => self.command_search_bar(search, cx),
                None if godot => self.godot_title_bar(window, cx),
                None => self.toolbar(cx),
            })
            .children(self.recovery_banner(cx))
            .children(self.revival_banner(cx))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    .pb_1()
                    .when(!godot, |body| body.pt_1())
                    .overflow_hidden()
                    .child(self.workspace_body(window.scale_factor(), cx)),
            )
            .children((!godot).then(|| {
                div()
                    .h(theme::tall(STATUS_BAR))
                    .w_full()
                    .flex_none()
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .bg(rgb(theme::get().bar))
                    .border_t_1()
                    .border_color(rgb(theme::get().border))
                    .child(div().flex().flex_none().gap_1().child(self.output_button(cx)).child(self.debugger_button(cx)).child(self.animation_button(cx)).children(self.tile_set_button(cx)).children(self.sprite_frames_button(cx)))
                    .child(
                        div().flex_1().min_w_0().truncate().child(crate::keys::label(if self.status.is_empty() {
                            match self.selected_paths.len() {
                                0 => "Aucune sélection".into(),
                                1 => "1 nœud sélectionné".into(),
                                count => format!("{count} nœuds sélectionnés"),
                            }
                        } else {
                            self.status.clone()
                        })),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().muted))
                            .children((self.panel_shown(Panel::Viewport) && !searching).then_some(
                                if self.camera_view.is_some() { "Échap  Quitter l’aperçu caméra".to_owned() }
                                else if self.painting() { crate::keys::label(self.cells_hint()).to_string() }
                                else {
                                    format!(
                                        "Clic droit  Orbiter     Molette  Zoomer     {}  Cadrer",
                                        self.shortcut_text(commands::Command::Frame).unwrap_or_default()
                                    )
                                },
                            )),
                    )
            }))
            .children(self.drop_preview(cx))
            .children(self.proposal_card(window, cx))
            .children(self.workspace_controls(window, cx))
            .children(self.panel_menu(window, cx))
            .children(self.create_dialog(window, cx))
            .children(self.cutter_window(window, cx))
            .children(self.batch_rename_dialog(cx))
            .children(self.external_dialog(cx));
        div().size_full().relative().child(gate).child(root)
    }
}
