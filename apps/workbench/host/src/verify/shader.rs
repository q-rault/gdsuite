//! The `shader` mode: a shader opens in the Script panel, Godot's errors
//! show while it is typed, and the saved code changes the preview at once.

use crate::{Workbench, script::buffer::Pos};
use gpui::{App, WeakEntity, Window};
use objc2::{msg_send, rc::Retained};
use objc2_io_surface::IOSurface;
use std::time::{Duration, Instant};

const SHADER: &str = "res://shader/tint.gdshader";
/// The line of `ALBEDO`, from 0.
const LINE: usize = 4;

fn replace_line(this: &mut Workbench, text: &str) {
    let open = this.script.open.as_mut().expect("the shader is open");
    let end = open.buffer.line(LINE).len();
    open.buffer.select(Pos::new(LINE, 0), Pos::new(LINE, end));
    open.buffer.insert(text);
}

/// Whether Godot checked the text as it is now.
fn checked(this: &Workbench) -> bool {
    this.script.open.as_ref().is_some_and(|open| open.analyzed == Some(open.buffer.version()))
}

fn is_color(color: Option<[f32; 3]>, expected: [f32; 3]) -> bool {
    color.is_some_and(|color| color.iter().zip(expected).all(|(value, expected)| (value - expected).abs() < 0.1))
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window.spawn(cx, async move |cx| {
        let start = Instant::now();
        let mut step = 0;
        let renderer = std::env::var("WORKBENCH_TEST_RENDERER").unwrap_or_else(|_| "forward_plus".into());
        let restart = renderer == "gl_compatibility";
        let last = if restart { 13 } else { 9 };
        let mut project_before = String::new();
        let mut pid = 0;
        let mut turn = 0;
        loop {
            super::turn(&entity, cx, 50).await;
            let done = cx.update(|window, cx| {
                entity.update(cx, |this, cx| {
                    assert!(start.elapsed() < Duration::from_secs(40), "shader step {step}: {}", this.status);
                    if this.busy() {
                        return;
                    }
                    let red = [1.0, 0.0, 0.0];
                    let blue = [0.0, 0.0, 1.0];
                    match step {
                        // The box shows the shader's red, framed in the preview.
                        0 => {
                            assert_eq!(this.selected_paths.as_slice(), ["Box"]);
                            this.send("frame");
                            // The gizmo of a selected node would hide the center.
                            this.select("", false);
                        }
                        1 if !this.selected_paths.is_empty() => return,
                        1 => {
                            this.pixels = None;
                            this.send("pixel_probe");
                        }
                        2 if this.pixels.is_none() => return,
                        2 => {
                            assert!(is_color(this.pixels, red), "the shader's red: {:?}", this.pixels);
                            println!("SHADER PREVIEW PASS the box shows the shader");
                            let file = this.files.absolute(std::path::Path::new("shader/tint.gdshader")).unwrap();
                            this.open_script(&file, cx);
                            let open = this.script.open.as_ref().expect("the shader opens in the Script panel");
                            assert!(open.shader && open.resource == SHADER, "{}", this.status);
                            assert_eq!(open.buffer.line(LINE), "\tALBEDO = vec3(1.0, 0.0, 0.0);");
                            replace_line(this, "\tALBEDO = vec3(1.0, 0.0, 0.0).rgbx;");
                        }
                        3 if !checked(this) => return,
                        3 => {
                            let open = this.script.open.as_ref().unwrap();
                            let first = open.diagnostics.first().expect("Godot's error while typing");
                            assert_eq!(first.line, LINE, "{first:?}");
                            assert!(first.message.contains("rgbx"), "{first:?}");
                            println!("SHADER ERRORS PASS {}", first.message);
                            replace_line(this, "\tALBEDO = vec3(0.0, 0.0, 1.0);");
                        }
                        4 if !checked(this) => return,
                        4 => {
                            assert!(this.script.open.as_ref().unwrap().diagnostics.is_empty());
                            // Not saved yet: the preview keeps the saved code.
                            this.pixels = None;
                            this.send("pixel_probe");
                            turn = this.ask_turn().unwrap();
                        }
                        5 if this.pixels.is_none() => return,
                        5 => {
                            // Godot draws at the end of its frame, after it read all that was asked.
                            assert!(this.test.pixels_after < turn, "a turn ends before the image asked before it");
                            assert!(is_color(this.pixels, red), "unsaved code is not shown: {:?}", this.pixels);
                            assert!(this.save_script());
                            this.pixels = None;
                            this.send("pixel_probe");
                        }
                        6 if this.pixels.is_none() => return,
                        6 => {
                            assert!(is_color(this.pixels, blue), "the saved code shows at once: {:?}", this.pixels);
                            println!("SHADER SAVE PASS the preview takes the saved code");
                            // A mistake saved anyway goes to Sortie, as in Godot.
                            replace_line(this, "\tALBEDO = nope;");
                            assert!(this.save_script());
                        }
                        7 if !this.output.stream.contains("SHADER ERROR: res://shader/tint.gdshader:5 - Unknown identifier") => return,
                        7 => {
                            let open = this.script.open.as_mut().unwrap();
                            assert!(open.buffer.undo());
                            assert_eq!(open.buffer.line(LINE), "\tALBEDO = vec3(0.0, 0.0, 1.0);");
                            assert!(this.save_script());
                            this.pixels = None;
                            this.send("pixel_probe");
                        }
                        8 if this.pixels.is_none() => return,
                        8 => {
                            assert!(is_color(this.pixels, blue), "fixed again: {:?}", this.pixels);
                            // Sample what the host actually displays, after the viewport probe
                            // and the independent Metal completion both reached their readers.
                            let surface: Option<Retained<IOSurface>> = unsafe { msg_send![&*this.layer.0, contents] };
                            let Some(surface) = surface else { return };
                            let (width, height): (u32, u32) = unsafe {
                                let (width, height): (usize, usize) = (msg_send![&*surface, width], msg_send![&*surface, height]);
                                (width as u32, height as u32)
                            };
                            let [r, g, b, _] = shared::read_pixel(&surface, width / 2, height / 2);
                            if b < 230 || r > 20 || g > 20 {
                                return;
                            }
                            let [top_r, top_g, top_b, _] = shared::read_pixel(&surface, width / 2, height * 46 / 100);
                            println!("SHARED PIXEL {renderer} {top_r} {top_g} {top_b} / {r} {g} {b}");
                            for raw in ["Cannot combine", "--Main Shader--", "Attempted to free", "Shader compilation failed"] {
                                assert!(!this.output.stream.contains(raw), "Godot's own print stays out of Sortie: {raw}");
                            }
                            for (name, message) in [
                                ("format", "Le formatage ne concerne que les scripts GDScript."),
                                ("definition", "Aller à la définition ne concerne que les scripts GDScript."),
                            ] {
                                match name {
                                    "format" => this.format_script(),
                                    _ => this.go_to_definition(cx),
                                }
                                assert_eq!(this.status, message);
                            }
                            println!("SHADER OUTPUT PASS a saved error reaches Sortie, GDScript tools stay out");
                        }
                        9 => {
                            crate::demo::clip("renderer-restart");
                            crate::demo::frame(window, 800, None);
                            this.select("Box", false);
                        }
                        10 if this.selected_paths.as_slice() != ["Box"] => return,
                        10 => this.duplicate_selection(),
                        11 if !this.document.dirty() => return,
                        11 => {
                            let file = this.files.root().join("project.godot");
                            if pid == 0 {
                                pid = this.engine.id();
                                project_before = std::fs::read_to_string(&file).unwrap();
                                let changed = project_before.replace("renderer/rendering_method=\"gl_compatibility\"", "renderer/rendering_method=\"mobile\"");
                                assert_ne!(changed, project_before);
                                std::fs::write(file, changed).unwrap();
                                return;
                            }
                            if this.engine.id() == pid {
                                return;
                            }
                            assert!(this.document.dirty() && this.document.can_undo());
                            assert!(this.nodes.iter().any(|row| row.path == "BoxCopy"));
                            println!("RENDERER RESTART PASS unsaved scene edits survived");
                            std::fs::write(file, &project_before).unwrap();
                        }
                        12 => {
                            crate::demo::frame(window, 1600, None);
                            crate::demo::clip_end();
                        }
                        _ => unreachable!(),
                    }
                    step += 1;
                    cx.notify();
                })
                .unwrap();
                if step == last {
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
