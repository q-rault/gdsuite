//! The scene tree panel and the palette that adds a node.

use crate::*;
use crate::fit::Fit;

impl Workbench {
    pub(crate) fn tree_panel(&self, cx: &mut Context<Self>) -> gpui::Div {
        let entity = cx.entity();
        let geometry = entity.clone();
        if theme::godot() || self.layout.interface().modern() {
            return self.godot_tree_panel(cx);
        }
        let rows = self.nodes.clone();
        let selected = self.selected_paths.clone();
        let verify = self.verify.clone();
        let primary = self.selection.clone();
        let verify_reparent = self.modes.reparent;
        let verify_collections = self.modes.collections;
        let verify_late = self.modes.late;
        let session = self.modes.session;
        let (kinds, lost) = self.compare.kind();
        div()
            .w_full()
            .h_full()
            .flex_none()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::surface(true)))
            .child(self.pane_header(
                Panel::Scene,
                if selected.len() > 1 {
                    format!("{} sélectionnés", selected.len())
                } else {
                    format!("{} nœuds", rows.len())
                },
                None,
                cx,
            ))
            .children(self.document.is_empty().then(|| self.root_choice(cx)))
            .child(
                uniform_list("scene-tree", rows.len(), move |range, _, _| {
                    range
                        .map(|index| {
                            let row = &rows[index];
                            let path = row.path.clone();
                            let tree = entity.clone();
                            let active = selected.contains(&path);
                            let focus = primary == path;
                            let drag = tree.clone();
                            let drop = tree.clone();
                            let target = path.clone();
                            let file_drop = tree.clone();
                            let file_target = path.clone();
                            let label = row.name.clone();
                            div()
                                .id(("scene-row", index))
                                .w_full()
                                .relative()
                                .h(theme::tall(ROW_HEIGHT))
                                .flex()
                                .items_center()
                                .pl(px(12. + (row.depth as f32 * 13.).min(99.)))
                                .pr_2()
                                .border_l_2()
                                .border_color(rgb(if focus { theme::get().accent } else { theme::surface(true) }))
                                .bg(rgb(if active {
                                    theme::get().selected
                                } else {
                                    theme::surface(true)
                                }))
                                .hover(|style| {
                                    style.bg(rgb(if active {
                                        theme::get().selected
                                    } else {
                                        theme::get().hover
                                    }))
                                })
                                .drag_over::<SceneRowDrag>(|style, _, _, _| {
                                    style.bg(rgb(theme::get().accent)).text_color(rgb(theme::get().accent_ink))
                                })
                                .drag_over::<files::SceneFileDrag>(|style, _, _, _| {
                                    style.bg(rgb(theme::get().accent)).text_color(rgb(theme::get().accent_ink))
                                })
                                .on_drop(move |drag: &files::SceneFileDrag, _, cx| {
                                    file_drop.update(cx, |this, cx| {
                                        if let Err(error) = this.drop_scene_file_on_node(&drag.0, &file_target) {
                                            this.status = error;
                                        }
                                        cx.notify();
                                    });
                                })
                                .on_drag(SceneRowDrag(path.clone()), move |_, _, window, cx| {
                                    drag.update(cx, |this, cx| {
                                        this.tree_dragging = true;
                                        window.focus(&this.focus, cx);
                                        cx.notify();
                                    });
                                    cx.new(|_| workspaces::DragLabel(label.clone().into()))
                                })
                                .on_drop(move |drag: &SceneRowDrag, _, cx| {
                                    drop.update(cx, |this, cx| {
                                        this.release_row();
                                        if crate::mutants::on("drop-row") {
                                            // Nothing.
                                        } else if let Err(error) = this.drop_scene_node(&drag.0, &target) {
                                            this.status = error;
                                        }
                                        cx.notify();
                                    });
                                })
                                .gap_2()
                                .text_color(rgb(if active { theme::get().text } else { theme::get().muted }))
                                .when(focus, |entry| entry.font_weight(gpui::FontWeight::SEMIBOLD))
                                // Godot's icon of the node's class, as in its Scene dock.
                                .child(match icons::class(row) {
                                    Some(icon) => div().flex_none().size(px(16.)).child(icons::picture(&icon, 16.)),
                                    None => div().flex_none().size(px(7.)).rounded(crate::theme::small()).bg(rgb(node_color(row))),
                                })
                                .child(div().min_w_0().truncate().child(row.name.clone()))
                                .children(row.inherited.then(|| div().text_size(theme::text(10.)).text_color(rgb(theme::get().muted)).child("hérité")))
                                .children(row.locked.then(|| theme::icon("Lock", theme::get().muted)))
                                .children(row.grouped.then(|| theme::icon("Group", theme::get().muted)))
                                .children((lost.contains(&path) || kinds.contains_key(&path)).then(|| {
                                    // How the node differs from the compared version, at the end of its row.
                                    let mark = |kind: crate::compare::Kind| div().text_color(rgb(kind.color())).child(kind.letter());
                                    div().ml_auto().flex().flex_none().gap_1().text_size(theme::text(11.))
                                        .children(lost.contains(&path).then(|| mark(crate::compare::Kind::Removed)))
                                        .children(kinds.get(&path).map(|kind| mark(*kind)))
                                }))
                                .children((verify_collections && (path == "Reflection2" || path == "GridMap") || verify_late).then(|| {
                                    let geometry = tree.clone();
                                    let name = format!("row:{path}");
                                    workspaces::hit_point(move |point, cx| {
                                        geometry.update(cx, |this, _| {
                                            this.test.points.insert(name.clone(), point);
                                        });
                                    })
                                }))
                                .children((verify.as_ref() == Some(&path) || (verify_reparent && path == "ExtraFloor2")).then(|| {
                                    let geometry = tree.clone();
                                    let source = verify.as_ref() == Some(&path);
                                    workspaces::hit_point(move |point, cx| {
                                        geometry.update(cx, |this, _| {
                                            if source {
                                                this.test.scene_row = Some(point);
                                            } else {
                                                this.test.drop_row = Some(point);
                                            }
                                        });
                                    })
                                }))
                                .children(session.then(|| {
                                    let geometry = tree.clone();
                                    let name = format!("row:{path}");
                                    workspaces::hit_box(move |hitbox, cx| {
                                        geometry.update(cx, |this, _| _ = this.test.mark(name.clone(), hitbox));
                                    })
                                }))
                                .on_mouse_down(MouseButton::Right, {
                                    let tree = tree.clone();
                                    let path = path.clone();
                                    move |event, _, cx| {
                                        tree.update(cx, |this, cx| {
                                            this.open_tree_menu(&path, event.position);
                                            cx.notify();
                                        })
                                    }
                                })
                                .on_mouse_down(MouseButton::Left, {
                                    let (tree, path) = (tree.clone(), path.clone());
                                    move |event, _, cx| {
                                        tree.update(cx, |this, cx| {
                                            this.press_row(&path, event.modifiers.shift);
                                            cx.notify();
                                        })
                                    }
                                })
                                .on_click(move |_, _, cx| {
                                    tree.update(cx, |this, cx| {
                                        this.click_row(&path);
                                        cx.notify();
                                    })
                                })
                        })
                        .collect::<Vec<_>>()
                })
                .track_scroll(&self.tree_scroll)
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .child(
                canvas(
                    move |bounds, _, cx| geometry.update(cx, |this, _| this.scene_pane = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(self.context_menu_view(Panel::Scene, self.scene_pane, cx))
    }

    /// The Scene dock as Godot draws it, with the same clicks and drags.
    fn godot_tree_panel(&self, cx: &mut Context<Self>) -> gpui::Div {
        let entity = cx.entity();
        let geometry = entity.clone();
        let shown = self.godot_rows();
        let margins = self.godot_margins(&shown, cx);
        let rows = self.nodes.clone();
        let selected = self.selected_paths.clone();
        let verify = self.verify.is_some();
        let (kinds, lost) = self.compare.kind();
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::surface(true)))
            // Godot has the name of the dock on its tab.
            .children((!theme::godot()).then(|| self.pane_header(Panel::Scene, "", None, cx)))
            .child(self.godot_scene_tools(cx))
            .children(theme::godot().then(|| self.pane_header(Panel::Scene, "", None, cx)))
            .children(self.document.is_empty().then(|| self.root_choice(cx)))
            .child(
                uniform_list("scene-tree", shown.len(), move |range, _, _| {
                    range
                        .map(|place| {
                            let row = &rows[shown[place]];
                            let margin = &margins[place];
                            let path = row.path.clone();
                            let active = selected.contains(&path);
                            let (select, menu, drag, drop, file_drop) = (entity.clone(), entity.clone(), entity.clone(), entity.clone(), entity.clone());
                            let (clicked, target, file_target, label) = (path.clone(), path.clone(), path.clone(), row.name.clone());
                            let left = margin.icon_at() - 4.;
                            // The end of the row belongs to its buttons.
                            let buttons = 8. + 20. * godot::row_button_count(row) as f32;
                            div()
                                .id(("scene-row", place))
                                .w_full()
                                .h(theme::tall(godot::ROW))
                                .relative()
                                .children(margin.draw(place, &path))
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(left))
                                        .right(px(26.))
                                        .top_0()
                                        .h_full()
                                        .rounded(px(3.))
                                        .when(active, |row| row.bg(rgb(crate::theme::get().row)))
                                        .when(!active, |row| row.hover(|style| style.bg(rgb(crate::theme::get().over_panel(crate::godot::HOVER))))),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(margin.icon_at()))
                                        .right(px(buttons))
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .text_color(godot::row_text(active))
                                        .child(match icons::class(row) {
                                            Some(icon) => div().flex_none().size(px(16.)).child(icons::picture(&icon, 16.)),
                                            None => div().flex_none().size(px(16.)),
                                        })
                                        // Without room for a letter, the pointer still gives the name.
                                        .child(div().id("name").min_w_0().tooltip(theme::hint(format!("{} · {}", row.name, row.class))).child(Fit::new(row.name.clone()).or_letter()))
                                        .children(row.unique.then(|| div().flex_none().text_color(rgb(theme::get().muted)).child("%")))
                                        .children((lost.contains(&path) || kinds.contains_key(&path)).then(|| {
                                            let mark = |kind: crate::compare::Kind| div().text_color(rgb(kind.color())).child(kind.letter());
                                            div().ml_auto().flex().flex_none().gap_1().text_size(theme::text(11.))
                                                .children(lost.contains(&path).then(|| mark(crate::compare::Kind::Removed)))
                                                .children(kinds.get(&path).map(|kind| mark(*kind)))
                                        })),
                                )
                                .children(verify.then(|| {
                                    let geometry = entity.clone();
                                    let name = format!("row:{path}");
                                    workspaces::hit_box(move |hitbox, cx| {
                                        geometry.update(cx, |this, _| {
                                            let point = this.test.mark(name.clone(), hitbox);
                                            if this.verify.as_deref() == name.strip_prefix("row:") {
                                                this.test.scene_row = Some(point);
                                            } else if name == "row:ExtraFloor2" {
                                                this.test.drop_row = Some(point);
                                            }
                                            this.test.points.insert(name.clone(), point);
                                        });
                                    })
                                }))
                                .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                                    menu.update(cx, |this, cx| {
                                        this.open_tree_menu(&path, event.position);
                                        cx.notify();
                                    })
                                })
                                .on_mouse_down(MouseButton::Left, {
                                    let (select, clicked) = (select.clone(), clicked.clone());
                                    move |event, _, cx| {
                                        // Godot adds to the selection with ⌘ too.
                                        select.update(cx, |this, cx| {
                                            this.press_row(&clicked, event.modifiers.shift || crate::keys::command(event.modifiers));
                                            cx.notify();
                                        })
                                    }
                                })
                                .on_click(move |_, _, cx| {
                                    select.update(cx, |this, cx| {
                                        this.click_row(&clicked);
                                        cx.notify();
                                    })
                                })
                                .drag_over::<SceneRowDrag>(|style, _, _, _| style.bg(rgb(theme::get().accent)))
                                .drag_over::<files::SceneFileDrag>(|style, _, _, _| style.bg(rgb(theme::get().accent)))
                                .on_drop(move |drag: &files::SceneFileDrag, _, cx| {
                                    file_drop.update(cx, |this, cx| {
                                        if let Err(error) = this.drop_scene_file_on_node(&drag.0, &file_target) {
                                            this.status = error;
                                        }
                                        cx.notify();
                                    });
                                })
                                .on_drag(SceneRowDrag(row.path.clone()), move |_, _, window, cx| {
                                    drag.update(cx, |this, cx| {
                                        this.tree_dragging = true;
                                        window.focus(&this.focus, cx);
                                        cx.notify();
                                    });
                                    cx.new(|_| workspaces::DragLabel(label.clone().into()))
                                })
                                .on_drop(move |drag: &SceneRowDrag, _, cx| {
                                    drop.update(cx, |this, cx| {
                                        this.release_row();
                                        if crate::mutants::on("drop-row") {
                                            // Nothing.
                                        } else if let Err(error) = this.drop_scene_node(&drag.0, &target) {
                                            this.status = error;
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(godot::row_buttons(row, place, verify, &entity))
                        })
                        .collect::<Vec<_>>()
                })
                .track_scroll(&self.tree_scroll)
                .flex_1()
                .min_h_0()
                .w_full()
                .mt(px(10.)),
            )
            .child(
                canvas(
                    move |bounds, _, cx| geometry.update(cx, |this, _| this.scene_pane = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(self.context_menu_view(Panel::Scene, self.scene_pane, cx))
    }

    pub(crate) fn add_palette(&self, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .relative()
            .children(self.point_of("add-palette".into(), cx))
            .flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_2()
            .bg(rgb(theme::get().chrome))
            .children((if self.canvas_scene() { NodeKind::CANVAS.as_slice() } else { NodeKind::ALL.as_slice() }).iter().copied().map(|kind| {
                button(kind.label(), true)
                    .id(kind.label())
                    .px_2()
                    .text_size(theme::text(11.))
                    .cursor_pointer()
                    .relative()
                    .children(self.point_of(format!("add-palette:{}", kind.label()), cx))
                    .children(((self.modes.create || self.modes.level) && kind == NodeKind::Cube).then(|| {
                        let entity = cx.entity();
                        canvas(
                            move |bounds, _, cx| {
                                entity.update(cx, |this, _| {
                                    this.test.create_button = Some(bounds.center())
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.choose_node_kind(kind, window, cx);
                            cx.notify();
                        }),
                    )
            }))
    }
}

pub(crate) fn node_color(row: &SceneNode) -> u32 {
    if !row.spatial {
        return theme::get().disabled;
    }
    let class = &row.class;
    let [red, green, blue] = theme::get().axes;
    if !theme::dark() {
        return if class.contains("Light") { theme::get().warning } else if class.contains("Mesh") || class == "GridMap" { red } else if class.contains("Camera") { blue } else { green };
    }
    if class.contains("Light") {
        0xe9bc74
    } else if class.contains("Mesh") || class == "GridMap" {
        0xf1a479
    } else if class.contains("Camera") {
        0x89b8ee
    } else {
        0x99ba9d
    }
}
