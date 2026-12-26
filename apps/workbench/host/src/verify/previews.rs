//! The `previews` mode: Godot draws the pictures of a node's material and
//! mesh for the inspector, and of a texture and a material file for
//! Fichiers; a picture follows its resource when it changes.

use crate::{Workbench, previews};
use gpui::{App, WeakEntity, Window};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MATERIAL: &str = "material_override";
const TEXTURE: &str = "res://preview/green.png";
const MATERIAL_FILE: &str = "res://preview/blue_material.tres";

/// The average color of a picture's opaque pixels, and how many there are.
pub(crate) fn average(png: &[u8]) -> ([f32; 3], usize) {
    let image = image::load_from_memory(png).expect("Godot sends a PNG").to_rgba8();
    let mut sum = [0f32; 3];
    let mut count = 0;
    for pixel in image.pixels().filter(|pixel| pixel[3] > 128) {
        for (total, value) in sum.iter_mut().zip(pixel.0) {
            *total += f32::from(value) / 255.;
        }
        count += 1;
    }
    (sum.map(|total| total / count.max(1) as f32), count)
}

/// Whether one color channel stands out.
pub(crate) fn dominant(color: [f32; 3], channel: usize) -> bool {
    (0..3).all(|other| other == channel || color[channel] > color[other] * 1.5 + 0.05)
}

fn ready(this: &Workbench, key: &str) -> bool {
    this.previews.is_fresh(key)
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window.spawn(cx, async move |cx| {
        let start = Instant::now();
        let mut step = 0;
        loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let done = cx.update(|window, cx| {
                entity.update(cx, |this, cx| {
                    assert!(start.elapsed() < crate::verify::patience(40), "previews step {step}: {}", this.status);
                    if this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() {
                        return;
                    }
                    let material = previews::node_key("Ball", MATERIAL);
                    let mesh = previews::node_key("Ball", "mesh");
                    match step {
                        0 if this.properties.path.as_deref() != Some("Ball") => return,
                        0 => {}
                        1 if !ready(this, &material) || !ready(this, &mesh) => return,
                        1 => {
                            let (color, count) = average(this.previews.png(&material).expect("the material's picture"));
                            assert!(count > 500 && dominant(color, 0), "a red sphere: {color:?} on {count} pixels");
                            let (_, count) = average(this.previews.png(&mesh).expect("the mesh's picture"));
                            assert!(count > 500, "the mesh fills the picture: {count} pixels");
                            assert!(this.previews.picture(&material).is_some(), "the inspector shows it");
                            println!("PREVIEWS INSPECTOR PASS the material and the mesh have Godot's pictures");
                            this.files.show(PathBuf::from("preview"));
                        }
                        2 if !ready(this, &previews::file_key(TEXTURE)) || !ready(this, &previews::file_key(MATERIAL_FILE)) => return,
                        2 => {
                            let (color, count) = average(this.previews.png(&previews::file_key(TEXTURE)).expect("the texture's picture"));
                            assert!(count > 100 && dominant(color, 1), "the green texture: {color:?}");
                            let (color, _) = average(this.previews.png(&previews::file_key(MATERIAL_FILE)).expect("the material file's picture"));
                            assert!(dominant(color, 2), "the blue material file: {color:?}");
                            assert!(this.previews.png(&previews::file_key("res://preview/demo.tscn")).is_none(), "no picture for a scene");
                            println!("PREVIEWS FILES PASS Fichiers shows the texture and the material file");
                            this.edit_property("material_override›albedo_color", serde_json::json!([0.0, 0.0, 1.0, 1.0])).unwrap();
                        }
                        3 if !ready(this, &material) => return,
                        3 => {
                            let (color, _) = average(this.previews.png(&material).unwrap());
                            assert!(dominant(color, 2), "the picture follows the new color: {color:?}");
                            this.history(false);
                        }
                        4 if !ready(this, &material) => return,
                        4 => {
                            let (color, _) = average(this.previews.png(&material).unwrap());
                            assert!(dominant(color, 0), "undone, red again: {color:?}");
                            assert!(!this.document.dirty());
                            println!("PREVIEWS EDIT PASS the picture follows an edit and its undo");
                        }
                        _ => unreachable!(),
                    }
                    step += 1;
                    cx.notify();
                })
                .unwrap();
                if step == 5 {
                    window.remove_window();
                    true
                } else {
                    false
                }
            })
            .unwrap();
            if done {
                break;
            }
        }
    })
    .detach();
}
