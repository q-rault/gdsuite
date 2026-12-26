use crate::{NodeKind, TestInput, Workbench, run_test_input, transform::Component};
use gpui::{App, WeakEntity, Window, point, px};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window.spawn(cx, async move |cx| {
        let start = Instant::now();
        let mut step = 0;
        loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let done = cx.update(|window, cx| {
                let scale = window.scale_factor();
                let input = entity.update(cx, |this, cx| {
                    assert!(start.elapsed() < crate::verify::patience(30), "canvas step {step}: {}", this.status);
                    if this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() {
                        return None;
                    }
                    match step {
                        0 => {
                            assert!(this.canvas_scene());
                            assert_eq!(this.selected_paths.as_slice(), ["Tile"]);
                            if !this.canvas_pixels_verified {
                                this.send("frame");
                                this.send("canvas_pixel_probe");
                                return None;
                            }
                            this.edit_property("position", serde_json::json!([96, 70])).unwrap();
                        }
                        1 => {
                            assert!(this.document.text().contains("position = Vector2(96, 70)"), "{}", this.status);
                            this.history(false);
                        }
                        2 => {
                            assert!(!this.document.dirty());
                            this.history(true);
                        }
                        3 => {
                            assert!(this.document.text().contains("position = Vector2(96, 70)"));
                            assert!(this.save());
                            this.send("frame");
                            let center = this.view.center();
                            let [x, y] = this.point_in_viewport(center, scale);
                            this.send(&format!("zoom 0.8 {x} {y}"));
                            this.send(&format!("orbit {} {} {x} {y}", 20.0 * scale, -15.0 * scale));
                            this.select("", false);
                        }
                        4 if this.selected_paths.is_empty() => {
                            step += 1;
                            return Some(TestInput::Click(this.view.center() + point(px(20.), px(-15.))));
                        }
                        4 => return None,
                        5 if this.selected_paths.as_slice() == ["Tile"] => {
                            this.send("frame");
                            step += 1;
                            let start = this.view.center();
                            return Some(TestInput::Drag { start, end: start + point(px(40. / scale), px(0.)), cancel: true, snap: false });
                        }
                        5 => return None,
                        6 => {
                            assert!(!this.document.dirty(), "Escape must restore the dragged node");
                            step += 1;
                            let start = this.view.center();
                            return Some(TestInput::Drag { start, end: start + point(px(40. / scale), px(0.)), cancel: false, snap: false });
                        }
                        7 => {
                            assert!(this.document.text().contains("position = Vector2(116, 70)"), "{}", this.status);
                            assert!(this.save());
                            this.set_component(Component::Rotation);
                            this.send("frame");
                            step += 1;
                            let center = this.view.center();
                            return Some(TestInput::Drag { start: center + point(px(0.), px(-30.)), end: center + point(px(30.), px(0.)), cancel: false, snap: false });
                        }
                        8 => {
                            assert!(this.document.text().contains("rotation = 1.57079"), "{}", this.document.text());
                            this.history(false);
                        }
                        9 => {
                            assert!(!this.document.dirty());
                            this.set_component(Component::Scale);
                            this.send("frame");
                            step += 1;
                            let center = this.view.center();
                            return Some(TestInput::Drag { start: center + point(px(30.), px(0.)), end: center + point(px(45.), px(0.)), cancel: false, snap: false });
                        }
                        10 => {
                            assert!(this.document.text().contains("scale = Vector2(1.5, 1.5)"), "{}", this.document.text());
                            this.history(false);
                        }
                        11 => {
                            assert!(!this.document.dirty());
                            this.open_tab(Path::new("stage/stage.tscn")).unwrap();
                        }
                        12 => {
                            assert!(!this.canvas_scene());
                            this.open_tab(Path::new("canvas/interface.tscn")).unwrap();
                        }
                        13 => {
                            assert!(this.canvas_scene());
                            this.select("Card", false);
                        }
                        14 if this.properties.path.as_deref() == Some("Card") => {
                            this.edit_property("color", serde_json::json!([0.0, 1.0, 0.0, 1.0])).unwrap();
                        }
                        14 => return None,
                        15 => {
                            assert!(this.document.text().contains("color = Color(0, 1, 0, 1)"), "{}", this.status);
                            assert!(this.save());
                            this.send("frame");
                            step += 1;
                            let start = this.view.center() + point(px(160. / scale), px(80. / scale));
                            return Some(TestInput::Drag { start, end: start + point(px(40. / scale), px(20. / scale)), cancel: false, snap: false });
                        }
                        16 => {
                            assert!(this.document.text().contains("offset_right = 200.0\noffset_bottom = 120.0"), "{}", this.document.text());
                            this.history(false);
                        }
                        17 => {
                            assert!(!this.document.dirty());
                            this.toggle_canvas_anchors();
                            this.send("frame");
                            step += 1;
                            let start = this.view.center() + point(px(8. - 200. / scale), px(8. - 140. / scale));
                            return Some(TestInput::Drag { start, end: start + point(px(200. / scale), px(140. / scale)), cancel: false, snap: false });
                        }
                        18 => {
                            assert!(this.document.text().contains("anchor_right = 0.5\nanchor_bottom = 0.5"), "{}", this.document.text());
                            assert!(this.document.text().contains("offset_right = 80.0\noffset_bottom = 40.0"));
                            this.history(false);
                        }
                        19 => {
                            assert!(!this.document.dirty());
                            this.history(true);
                        }
                        20 => {
                            assert!(this.document.text().contains("anchor_right = 0.5"));
                            this.edit_property("anchor_left", serde_json::json!(0.25)).unwrap();
                        }
                        21 => {
                            assert!(this.document.text().contains("anchor_left = 0.25"));
                            assert!(this.document.text().contains("offset_left = -30.0"));
                            this.history(false);
                        }
                        22 => {
                            assert!(this.document.text().contains("anchor_right = 0.5"));
                            assert!(!this.document.text().contains("anchor_left"));
                            assert!(this.save());
                            this.open_tab(Path::new("canvas/world.tscn")).unwrap();
                        }
                        23 => {
                            assert!(this.canvas_scene());
                            assert_eq!(this.selected_paths.as_slice(), ["Tile"]);
                            assert!(!this.document.dirty());
                            this.open_tab(Path::new("canvas/build.tscn")).unwrap();
                        }
                        24 => this.select(".", false),
                        25 if this.selected_paths.as_slice() == ["."] => {
                            this.toggle_add_palette(window, cx);
                            assert!(this.add_palette);
                            this.choose_node_kind(NodeKind::Node2D, window, cx);
                            cx.notify();
                        }
                        25 => return None,
                        26 | 31 | 38 => {
                            this.send("frame");
                            step += 1;
                            return Some(TestInput::Click(this.view.center()));
                        }
                        27 => {
                            assert_eq!(this.selected_paths.as_slice(), ["Node2D"]);
                            assert!(this.document.text().contains("position = Vector2(160, 120)"), "{}", this.document.text());
                            this.history(false);
                        }
                        28 => {
                            assert!(!this.document.dirty());
                            assert!(!this.nodes.iter().any(|node| node.path == "Node2D"));
                            this.history(true);
                        }
                        29 => {
                            assert_eq!(this.selected_paths.as_slice(), ["Node2D"]);
                            this.select(".", false);
                        }
                        30 if this.selected_paths.as_slice() == ["."] => {
                            this.choose_node_kind(NodeKind::ColorRect, window, cx);
                            cx.notify();
                        }
                        30 => return None,
                        32 => {
                            assert_eq!(this.selected_paths.as_slice(), ["ColorRect"]);
                            this.apply_canvas_preset(8).unwrap();
                        }
                        33 => {
                            assert!(this.document.text().contains("anchor_left = 0.5"));
                            this.apply_canvas_preset(15).unwrap();
                        }
                        34 => {
                            assert!(this.document.text().contains("anchor_right = 1.0\nanchor_bottom = 1.0"), "{}", this.document.text());
                            this.history(false);
                        }
                        35 => {
                            assert!(this.document.text().contains("anchor_left = 0.5"));
                            this.history(true);
                        }
                        36 => {
                            assert!(this.document.text().contains("anchor_right = 1.0\nanchor_bottom = 1.0"));
                            this.select("Tray", false);
                        }
                        37 if this.selected_paths.as_slice() == ["Tray"] => {
                            this.choose_node_kind(NodeKind::Button, window, cx);
                            cx.notify();
                        }
                        37 => return None,
                        39 => {
                            assert_eq!(this.selected_paths.as_slice(), ["Tray/Button"]);
                            assert!(this.document.text().contains("layout_mode = 2"));
                            this.drop_scene_file_on_node(Path::new("canvas/world.tscn"), "Node2D").unwrap();
                        }
                        40 => {
                            assert_eq!(this.selected_paths.as_slice(), ["Node2D/World"]);
                            assert!(this.save());
                        }
                        _ => unreachable!(),
                    }
                    step += 1;
                    None
                }).unwrap();
                if let Some(input) = input {
                    run_test_input(input, window, cx);
                }
                if step == 41 {
                    println!("CANVAS PASS direct gestures, anchors, 2D placement, scene instancing and layout presets support history and save");
                    window.remove_window();
                    true
                } else {
                    false
                }
            }).unwrap();
            if done { break; }
        }
    }).detach();
}
