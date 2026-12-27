//! The `particles` mode, with real clicks: a material and the visible area of
//! particles of the graphics card, the points of an image, then each kind
//! converted to the other. Godot then writes the scene again, line for line.

use super::materials::Test;
use crate::{Workbench, demo, test_key};
use gpui::{App, Modifiers, WeakEntity, Window};
use std::time::{Duration, Instant};

const STEPS: usize = 22;

impl Test<'_> {
    /// How many images Godot had drawn at the last turn. Asks for another turn.
    fn images_drawn(&mut self) -> u64 {
        self.with(|this| {
            this.ask_turn();
            this.test.images
        })
    }

    fn particles_step(&mut self, step: usize, images: &mut u64) -> bool {
        // These read the turn that the step before asked for.
        if (8..12).contains(&step) && !self.with(|this| this.test.turn_answered()) {
            return false;
        }
        match step {
            0 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Fire")) {
                    return false;
                }
                demo::clip("particles-2d");
                self.hit("particles:open");
            }
            1 => self.hit("particles:material"),
            2 => {
                self.holds("process_material = SubResource(\"ParticleProcessMaterial_");
                for _ in 0..12 {
                    std::thread::sleep(Duration::from_millis(60));
                    self.look(80);
                }
                self.fill("particles:seconds", "0,5");
                self.hit("particles:area");
            }
            3 => {
                let text = self.text();
                let area = text.split_once("visibility_rect = Rect2(").expect("an area").1.split(')').next().unwrap();
                let sides: Vec<f64> = area.split(", ").map(|side| side.parse().unwrap()).collect();
                assert!(sides[2] > 1. && sides[3] > 1. && sides[3] < 2000., "{area}");
                println!("PARTICLES AREA PASS measured while they play: {area}");
                self.hit("particles:mask");
            }
            4 => {
                self.drop_file("particles", "ring.png", "particles:image", Modifiers::default());
                self.hit("particles:border");
                self.hit("particles:direction:outward");
                self.hit("particles:colors");
                self.hit("particles:apply");
            }
            5 => {
                self.with(|this| assert!(this.status.starts_with("Particules"), "{}", this.status));
                for line in ["[sub_resource type=\"Image\"", "emission_shape = 5\n", "emission_point_texture = SubResource(\"ImageTexture_", "emission_normal_texture = ", "emission_color_texture = "] {
                    self.holds(line);
                }
                self.with(|this| this.history(false));
            }
            6 => {
                self.sprite_lacks("ImageTexture");
                self.with(|this| this.history(true));
            }
            7 => {
                self.holds("emission_shape = 5\n");
                println!("PARTICLES MASK PASS the border of a drawing, undone and redone");
                for _ in 0..16 {
                    std::thread::sleep(Duration::from_millis(60));
                    self.look(80);
                }
                demo::clip_end();
                self.hit("particles:pause");
                assert!(self.with(|this| this.particles_paused()));
                self.images_drawn();
            }
            // Particles move with the images: Godot draws none by itself once they stop.
            8 | 10 => {
                *images = self.images_drawn();
                std::thread::sleep(Duration::from_millis(200));
                self.images_drawn();
            }
            9 => {
                assert_eq!(self.images_drawn(), *images, "Godot still draws particles that are paused");
                test_key("ctrl-r", self.window, self.cx);
                assert!(!self.with(|this| this.particles_paused()), "started again, they play");
                self.images_drawn();
            }
            11 => {
                assert!(self.images_drawn() > *images, "Godot does not draw the particles that play");
                println!("PARTICLES PAUSE PASS Godot stops them, then plays them again");
                demo::clip("particles-convert");
                self.hit("particles:convert");
            }
            // The new class loads its icon.
            12 => self.holds("[node name=\"Fire\" type=\"CPUParticles2D\""),
            13 => {
                self.holds("[node name=\"Fire\" type=\"CPUParticles2D\" parent=\".\" unique_id=2]\n");
                self.holds("amount = 160\n");
                self.holds("emission_points = PackedVector2Array(");
                self.sprite_lacks("ParticleProcessMaterial");
                for _ in 0..16 {
                    std::thread::sleep(Duration::from_millis(60));
                    self.look(80);
                }
                demo::clip_end();
                self.sprite_lacks("ImageTexture");
                self.with(|this| this.history(false));
            }
            14 => {
                self.holds("type=\"GPUParticles2D\"");
                self.with(|this| this.history(true));
            }
            15 => {
                self.holds("[node name=\"Fire\" type=\"CPUParticles2D\"");
                self.with(|this| this.select("Smoke", false));
            }
            16 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Smoke")) {
                    return false;
                }
                self.hit("particles:solid");
                self.hit("particles:colors");
                self.hit("particles:apply");
            }
            17 => {
                let text = self.text();
                let smoke = text.split_once("[node name=\"Smoke\"").unwrap().1;
                assert!(smoke.contains("emission_shape = 4\nemission_points = PackedVector2Array("), "{smoke}");
                assert!(!smoke.split("\n[").next().unwrap().contains("emission_colors"), "without the colors");
                self.hit("particles:convert");
            }
            18 => {
                let text = self.text();
                let smoke = text.split_once("[node name=\"Smoke\" type=\"GPUParticles2D\" parent=\".\" unique_id=3 groups=[\"weather\"]]\nunique_name_in_owner = true\n").expect("the node stays where it was").1;
                assert!(smoke.contains("modulate = Color(1, 1, 1, 0.5)\n") && smoke.contains("process_material = SubResource(\"ParticleProcessMaterial_"), "{smoke}");
                self.holds("[node name=\"Under\" type=\"Node2D\" parent=\"Smoke\" unique_id=4]\n");
                println!("PARTICLES CONVERT PASS each kind to the other, with its group and its child");
                self.with(|this| this.select("Coal", false));
            }
            19 => {
                if self.with(|this| this.properties.path.as_deref() != Some("Coal")) {
                    return false;
                }
                self.hit("particles:colors");
                self.hit("particles:apply");
            }
            20 => {
                let file = self.with(|this| this.document.file_text("res://particles/coal.tres")).unwrap();
                assert!(file.contains("[resource]\n") && file.contains("emission_shape = 4\n"), "{file}");
                println!("PARTICLES FILE PASS a mask in the file of a material");
            }
            21 => assert!(self.with(|this| this.save()) && !self.with(|this| this.document.dirty())),
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            let mut images = 0;
            while step < STEPS {
                super::turn(&entity, cx, 50).await;
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "particles step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || !this.particles_settled()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).particles_step(step, &mut images) {
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
