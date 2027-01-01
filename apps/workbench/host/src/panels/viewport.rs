//! The 3D and 2D view panel, its header and its camera views.

use crate::*;
use commands::Command;

impl Workbench {
    pub(crate) fn set_camera_view(&mut self, path: &str) {
        self.send(&format!("camera_view {}", serde_json::json!(path)));
    }

    pub(crate) fn leave_camera_view(&mut self) {
        if self.camera_view.is_some() {
            self.set_camera_view("");
        }
    }

    pub(crate) fn frame_view(&mut self) {
        if !self.busy() && self.panel_shown(layout::Panel::Viewport) {
            self.leave_camera_view();
            self.send("frame");
        }
    }

    pub(crate) fn viewport_panel(&self, scale: f32, cx: &mut Context<Self>) -> gpui::Div {
        let entity = cx.entity();
        let two_d = self.canvas_scene();
        let view_box = cx.entity();
        let selected = self.nodes.iter().find(|row| row.path == self.selection);
        let control = two_d && self.selected_paths.len() == 1 && selected.is_some_and(|row| row.control);
        let layout = control && selected.is_some_and(|row| row.local && !row.managed);
        let editing = if let Some(path) = self.camera_view.clone() {
            div().flex_none().child(
                theme::control("Quitter l’aperçu caméra", true)
                    .text_size(theme::text(11.))
                    .id("leave-camera-view")
                    .relative()
                    .children(self.point_of("camera:leave".into(), cx))
                    .tooltip(move |_, cx| {
                        theme::tooltip(cx, format!("Vue depuis {path} · Échap pour quitter"))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.leave_camera_view()),
                    ),
            )
        } else {
            theme::tool_group()
                .rounded(crate::theme::medium())
                .bg(rgb(theme::get().field))
                .children(Component::ALL.map(|component| {
                    // Godot's names of its tools, and the icons of its toolbar.
                    let (icon, label) = match component {
                        Component::Position => (icons::MOVE, "Mode déplacement"),
                        Component::Rotation => (icons::ROTATE, "Mode rotation"),
                        Component::Scale if control => (icons::SCALE, "Redimensionner"),
                        Component::Scale => (icons::SCALE, "Mode mise à l’échelle"),
                    };
                    let active = self.component == component && !(two_d && self.canvas_anchors) && !self.painting();
                    theme::icon_control(icon, active)
                        .id(("transform-tool", component as usize))
                        .relative()
                        .children(self.point_of(format!("tool:{component:?}"), cx))
                        .tooltip(theme::hint(self.tip(label, Command::Tool(component))))
                        .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.stop_cells();
                            this.set_component(component);
                            cx.notify();
                        }),
                    )
                }))
                .children(two_d.then(|| {
                    theme::icon_control(icons::ANCHORS, self.canvas_anchors)
                        .id("canvas-anchors")
                        .relative()
                        .children(self.point_of("canvas:anchors".into(), cx))
                        .tooltip(theme::hint("Ancres : déplacer les ancres du Control sélectionné")).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                            if layout || this.canvas_anchors {
                                this.stop_cells();
                                this.toggle_canvas_anchors();
                                cx.notify();
                            }
                        }))
                }))
                .children(self.cells_button(cx))
                .children(self.particles_button(cx))
                .children(self.point_tools(cx))
                .children(self.region_control(cx))
        };
        let navigation = if two_d {
            theme::tool_group().children(layout.then(|| theme::icon_control(icons::LAYOUT, self.canvas_presets)
                .id("canvas-layout")
                .relative()
                .children(self.point_of("canvas:layout".into(), cx))
                .tooltip(theme::hint("Changer les ancrages, les offsets, la direction de croissance")).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    if !this.busy() {
                        this.canvas_presets = !this.canvas_presets;
                        this.add_palette = false;
                        cx.notify();
                    }
                })))).children([(icons::SNAP, Command::SmartSnap, self.layout.canvas_snapping().smart), (icons::SNAP_GRID, Command::GridSnap, self.layout.canvas_snapping().grid), (icons::MORE, Command::SnapSettings, self.snapping_shown)].map(|(icon, command, on)| {
                theme::icon_control(icon, on)
                    .id(icon)
                    .relative()
                    .children(self.point_of(format!("canvas:{command:?}"), cx))
                    .tooltip(theme::hint(self.tip(&command.label(), command)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                        this.run_command(command, window, cx);
                        cx.notify();
                    }))
            })).child(theme::icon_quiet(icons::FRAME).id("frame-canvas")
                .relative()
                .children(self.point_of("canvas:frame".into(), cx))
                .tooltip(theme::hint(self.tip("Encadrer la sélection", Command::Frame))).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.frame_view()),
            ))
        } else if self.camera_view.is_some() {
            div()
        } else {
            theme::tool_group()
                .child(
                    // Godot's toggle is pressed while the gizmo uses local axes.
                    theme::icon_control(icons::LOCAL_SPACE, !self.global_axes)
                    .id("local-space")
                    .tooltip(theme::hint("Utiliser les coordonnées locales"))
                    .relative()
                    .children(self.point_of("viewport:local-space".into(), cx))
                    .children(
                        (self.modes.global && !self.global_axes && self.test.step == 2).then(
                            || {
                                let geometry = entity.clone();
                                canvas(
                                    move |bounds, _, cx| {
                                        geometry.update(cx, |this, _| {
                                            this.test.axes_button = Some(bounds.center())
                                        })
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0()
                            },
                        ),
                    )
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.toggle_gizmo_space();
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    theme::icon_control(icons::SNAP, self.layout.snapping().on)
                        .id("snap")
                        .tooltip(theme::hint(self.snapping_tip()))
                        .relative()
                        .children(self.property_point("snap:switch".into(), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_snapping();
                                cx.notify();
                            }),
                        ),
                )
                .children(self.daylight_buttons(cx))
                .child(self.views_button(cx))
                .child(
                    theme::icon_quiet(icons::FRAME)
                        .id("frame-viewport")
                        .relative()
                        .children(self.point_of("viewport:frame".into(), cx))
                        .tooltip(theme::hint(self.tip("Focaliser la sélection", Command::Frame)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| {
                                this.frame_view();
                            }),
                        ),
                )
        };
        div()
            .w_full()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::get().window))
            .child(self.pane_header(Panel::Viewport, "", Some([editing, navigation]), cx))
            .children(self.add_palette.then(|| self.add_palette(cx)))
            .children(self.painting().then(|| self.cells_panel(cx)))
            .children(self.particles_panel(cx))
            .children(self.snapping_shown.then(|| if two_d { self.canvas_snapping_panel(cx) } else { self.snapping_panel(cx) }))
            .children((self.daylight_shown && !two_d).then(|| self.daylight_panel(cx)))
            .children((self.canvas_presets && layout).then(|| self.canvas_presets_panel(cx)))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .relative()
                    .overflow_hidden()
                    .child(div().absolute().inset_0().child(self.native.clone()))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .when(self.placing.is_some() || self.painting(), |view| view.cursor_crosshair())
                            .occlude()
                            .child(workspaces::hit_box(move |hitbox, cx| view_box.update(cx, |this, _| this.view_box = Some(hitbox.clone()))))
                            .drag_over::<files::SceneFileDrag>(|style, _, _, _| style.border_2().border_color(rgb(theme::get().accent)))
                            .on_drop(cx.listener(move |this, drag: &files::SceneFileDrag, window, cx| {
                                if let Err(error) = this.drop_scene_file(&drag.0, window.mouse_position(), scale) {
                                    this.status = error;
                                }
                                cx.notify();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(
                                    move |this, event: &gpui::MouseDownEvent, window, cx| {
                                        window.focus(&this.focus, cx);
                                        if this.leave_after() {
                                            cx.notify();
                                            return;
                                        }
                                        if this.modal_click(MouseButton::Left, event.position, scale, event.modifiers) {
                                            cx.notify();
                                            return;
                                        }
                                        this.begin_pointer(
                                            event.position,
                                            scale,
                                            event.modifiers,
                                        );
                                        cx.notify();
                                    },
                                ),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseUpEvent, _, cx| {
                                    // G, R and S end with a click, Enter or Escape, not a release.
                                    if this.modal_active() {
                                        return;
                                    }
                                    this.finish_pointer(Some((
                                        event.position,
                                        scale,
                                        event.modifiers,
                                        false,
                                    )));
                                    cx.notify();
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseUpEvent, _, cx| {
                                    // G, R and S end with a click, Enter or Escape, not a release.
                                    if this.modal_active() {
                                        return;
                                    }
                                    this.finish_pointer(Some((
                                        event.position,
                                        scale,
                                        event.modifiers,
                                        true,
                                    )));
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                    if this.modal_click(MouseButton::Right, event.position, scale, event.modifiers) {
                                        cx.notify();
                                        return;
                                    }
                                    if this.vertex_snap.is_some() && this.viewport_drag.is_some() {
                                        this.finish_pointer(None);
                                        cx.notify();
                                        return;
                                    }
                                    this.last_pointer = Some(event.position);
                                    // In the view that shows a proposal, it only turns the view.
                                    if !this.shows_after() {
                                        this.erase_point(event.position, scale);
                                    }
                                }),
                            )
                            .on_mouse_move(cx.listener(
                                move |this, event: &gpui::MouseMoveEvent, _, _| {
                                    if event.pressed_button == Some(MouseButton::Right)
                                        && (this.camera_view.is_none() || this.views.len() > 1)
                                        && !this.busy()
                                    {
                                        if let Some(last) =
                                            this.last_pointer.replace(event.position)
                                        {
                                            let delta = event.position - last;
                                            // The view under the pointer turns.
                                            let [x, y] = this.point_in_viewport(event.position, scale);
                                            let pixel_scale = if this.canvas_scene() { scale } else { 1.0 };
                                            this.send(&format!(
                                                "orbit {} {} {x} {y}",
                                                f32::from(delta.x) * pixel_scale,
                                                f32::from(delta.y) * pixel_scale
                                            ));
                                        }
                                    } else {
                                        this.last_pointer = None;
                                        this.move_pointer(
                                            event.position,
                                            scale,
                                            event.modifiers,
                                        );
                                    }
                                },
                            ))
                            .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, _| {
                                if !this.busy() && (this.camera_view.is_none() || this.views.len() > 1) {
                                    let delta = f32::from(event.delta.pixel_delta(px(14.)).y);
                                    let [x, y] = this.point_in_viewport(event.position, scale);
                                    this.send(&format!(
                                        "zoom {} {x} {y}",
                                        (-delta * 0.004).exp().clamp(0.5, 2.0)
                                    ));
                                }
                            }))
                            .child(
                                canvas(
                                    move |bounds, _, cx| {
                                        entity.update(cx, |this, _| {
                                            this.view = bounds;
                                            demo::set_view(bounds);
                                            if !this.layout_resizing() {
                                                let _ = this.engine.resize(
                                                    (f32::from(bounds.size.width) * scale).round()
                                                        as u32,
                                                    (f32::from(bounds.size.height) * scale).round()
                                                        as u32,
                                                );
                                            }
                                        })
                                    },
                                    |_, _, _, _| {},
                                )
                                .size_full(),
                            ),
                    ),
            )
    }
}
