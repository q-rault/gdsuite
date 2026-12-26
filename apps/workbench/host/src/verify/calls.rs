//! The `calls` mode, with real clicks: a track that calls a method of a script
//! with typed arguments, then sounds chosen, dropped from Fichiers, cut and
//! played, and an animation copied with them. Godot then plays the scene and
//! writes it again, line for line.

use super::materials::Test;
use crate::animation::ClipName;
use crate::layout::Panel;
use crate::{TestInput, Workbench, run_test_input, test_key, test_text};
use gpui::{App, WeakEntity, Window, point};
use std::path::Path;
use std::time::{Duration, Instant};

const ARGUMENTS: &str = "\"args\": [1.5, \"grand saut\"],\n\"method\": &\"hop\"\n";

impl Test<'_> {
    /// Clicks a control of the Animation panel.
    fn touch(&mut self, name: &str) {
        let at = self.spot(name);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    fn spot(&mut self, name: &str) -> gpui::Point<gpui::Pixels> {
        if let Some(track) = name.strip_prefix("track:") {
            // A row under the edge of the panel would take no click.
            let track = track.parse().unwrap();
            self.with(|this| this.animation.scroll.scroll_to_item(track));
            self.window.draw(self.cx).clear(self.cx);
        }
        self.with(|this| this.animation.verify_points.clear());
        self.window.draw(self.cx).clear(self.cx);
        self.with(|this| *this.animation.verify_points.get(name).unwrap_or_else(|| panic!("{name} was not drawn: {}", this.status)))
    }

    fn write(&mut self, text: &str) {
        test_text(text, self.window, self.cx);
        test_key("enter", self.window, self.cx);
    }

    fn sounds_line(&mut self, name: &str) -> usize {
        self.text().matches(&format!("path=\"res://calls/{name}\"")).count()
    }

    fn calls_step(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.entity.update(self.cx, |this, cx| this.reveal_panel(Panel::Animation, cx)).unwrap();
                // Room under the view for its four tracks.
                if crate::theme::godot() {
                    self.with(|this| this.layout.set_share(&[true, false], 0.25));
                }
                self.with(|this| this.select("Hero", false));
            }
            1 => {
                self.touch("add-track");
                self.touch("track-kind:Méthode");
            }
            2 => {
                self.holds("tracks/2/type = \"method\"\ntracks/2/imported = false\ntracks/2/enabled = true\ntracks/2/path = NodePath(\"Hero\")\n");
                self.with(|this| {
                    assert_eq!(this.animation.track, Some(2));
                    this.animation_pose(0.5);
                });
                self.touch("insert");
            }
            3 => {
                let names = self.with(|this| this.animation.methods.as_ref().map(|methods| methods.iter().map(|method| method.name.clone()).collect::<Vec<_>>()));
                let Some(names) = names else { return false };
                assert_eq!(names[0], "hop", "the methods of the script come first");
                assert!(names.contains(&"queue_free".into()) && !names.contains(&"_ready".into()), "{names:?}");
                self.write("hop");
            }
            4 => {
                if self.with(|this| this.animation.key.is_none()) {
                    return false;
                }
                self.holds("\"times\": PackedFloat32Array(0.5),\n\"transitions\": PackedFloat32Array(1),\n\"values\": [{\n\"args\": [0.0, \"saut\"],\n\"method\": &\"hop\"\n}]\n");
                self.with(|this| assert_eq!(this.animation.key.as_ref().unwrap().hint, "height, label"));
                self.touch("call-arguments");
                self.write("oups");
            }
            5 => {
                self.with(|this| assert!(this.status.starts_with("Ces arguments ne se lisent pas"), "{}", this.status));
                self.touch("call-arguments");
                self.write("1, 2, 3");
            }
            6 => {
                self.with(|this| assert_eq!(this.status, "hop attend de 1 à 2 arguments, pas 3."));
                self.touch("call-arguments");
                self.write("1.5, \"grand saut\"");
            }
            7 => {
                if self.with(|this| this.animation.key.is_none()) {
                    return false;
                }
                self.holds(ARGUMENTS);
                self.touch("call-change");
            }
            8 => {
                if self.with(|this| this.animation.methods.is_none()) {
                    return false;
                }
                test_text("set vis", self.window, self.cx);
                self.touch("call:set_visible");
            }
            9 => {
                self.holds("\"args\": [false],\n\"method\": &\"set_visible\"\n");
                self.with(|this| this.history(false));
            }
            10 => {
                self.holds(ARGUMENTS);
                println!("CALLS METHOD PASS a method of the script chosen, its arguments typed, wrong ones refused");
                self.with(|this| this.select("Voix", false));
            }
            11 => {
                // Godot answers a little later which node is chosen.
                if self.with(|this| this.selected_paths.as_slice() != ["Voix"]) {
                    return false;
                }
                self.touch("add-track");
                self.touch("track-kind:Son");
            }
            12 => {
                self.holds("tracks/3/type = \"audio\"\n");
                self.with(|this| this.animation_pose(0.5));
                self.touch("insert");
                self.write("bip");
            }
            13 => {
                if self.with(|this| this.animation.key.is_none()) {
                    return false;
                }
                assert_eq!(self.sounds_line("bip.wav"), 1);
                self.holds("[ext_resource type=\"AudioStream\"");
                self.touch("keyfield:0");
                self.write("9");
            }
            14 => {
                self.with(|this| assert_eq!(this.status, "Il ne resterait rien de ce son."));
                self.touch("keyfield:0");
                self.write("0.1");
            }
            15 => {
                self.holds("\"end_offset\": 0.0,\n\"start_offset\": 0.1,\n\"stream\": ExtResource(\"");
                self.with(|this| {
                    let track = &this.animation.current().unwrap().1.tracks[3];
                    assert_eq!(track.labels, ["bip.wav"]);
                    assert!((track.spans[0] - 0.2).abs() < 0.001, "{:?}", track.spans);
                    this.files.open_folder(Path::new("calls"));
                });
                // Dropped at three quarters of the timeline: 1.5 s of 2.
                let start = self.file_place("boum.wav");
                let row = self.spot("track:3").y;
                let end = self.with(|this| {
                    let bounds = this.animation.timeline_bounds();
                    point(bounds.origin.x + bounds.size.width * 0.75, row)
                });
                run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
                self.window.draw(self.cx).clear(self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            16 => {
                self.holds("\"times\": PackedFloat32Array(0.5, 1.5)\n");
                assert_eq!(self.sounds_line("boum.wav"), 1, "the scene used it already");
                println!("CALLS SOUND PASS chosen, cut at its start, then another dropped where it plays");
                self.touch("track:3");
                self.touch("track-remove");
            }
            17 => {
                assert_eq!((self.sounds_line("bip.wav"), self.sounds_line("boum.wav")), (0, 1), "an unused file leaves the scene");
                self.with(|this| this.history(false));
            }
            18 => {
                assert_eq!(self.sounds_line("bip.wav"), 1);
                self.touch("track:3");
                self.touch("track-blend");
            }
            19 => {
                self.holds("tracks/3/use_blend = false\n");
                self.entity.update(self.cx, |this, cx| {
                    this.animation_pose(0.);
                    this.animation_play(cx);
                }).unwrap();
            }
            20 => {
                // The sound at 0.5 s, the one the track 1 had at 1 s, and the one at 1.5 s.
                if self.with(|this| this.animation.playing.is_some()) {
                    return false;
                }
                self.with(|this| {
                    assert_eq!(this.test.heard, 3, "three sounds were heard");
                    this.animation_stop();
                });
                println!("CALLS PLAY PASS the preview plays each sound at its time, and calls nothing");
                self.with(|this| this.finish_clip_name(ClipName::Duplicate, "bis")).unwrap();
            }
            21 => {
                let text = self.text();
                assert_eq!((text.matches(ARGUMENTS).count(), text.matches("tracks/3/type = \"audio\"").count()), (2, 2));
                assert_eq!((self.sounds_line("bip.wav"), self.sounds_line("boum.wav")), (1, 1));
                println!("CALLS COPY PASS an animation copied with its sounds");
                assert!(self.with(|this| this.save()));
            }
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
            while step < 22 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(60), "calls step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.animation.pending_keys.is_some() || this.animation.pending_key.is_some()
                        })
                        .unwrap();
                    if !waiting && (Test { entity: &entity, window, cx }).calls_step(step) {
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
