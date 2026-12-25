//! Godot's answers to the edits of the animation panel.

use super::{Flow, payload};
use crate::*;

impl Workbench {
    pub(crate) fn on_animation_reset(&mut self, message: payload::AnimationReset, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationReset { restored, mismatched } = message;
        self.animation.halt();
        cx.notify();
        if self.modes.animation {
            assert!(restored > 0 && mismatched == 0, "{restored} values restored, {mismatched} differ");
            assert!(!self.document.dirty() && !self.document.can_undo());
            match self.test.step {
                3 => {
                    println!("ANIMATION STOP PASS {restored} values restored");
                    self.test.step = 4;
                    let length = self.animation.current().unwrap().1.length;
                    self.animation_pose(length * 0.3);
                }
                5 => {
                    println!("ANIMATION SELECT PASS selecting a node restored {restored} values");
                    self.test.step = 6;
                }
                step => panic!("unexpected animation reset at step {step}"),
            }
        }
        Flow::Continue(())
    }

    pub(crate) fn on_animation_properties(&mut self, message: payload::AnimationProperties, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationProperties { request, error, node, properties } = message;
        if self.animation.pending_properties != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_properties = None;
        match error {
            Some(error) => self.status = error,
            None => self.animation.properties = Some((node, properties)),
        }
        cx.notify();
        if self.modes.curves {
            return Flow::Break(Some(TestInput::Keys("bezier-pick")));
        }
        if self.modes.bezier {
            let (_, properties) = self.animation.properties.as_ref().expect("Godot listed the properties");
            let find = |name: &str| properties.iter().find(|property| property.name == name).unwrap_or_else(|| panic!("{name} missing"));
            assert!(find("target_position:y").curve && !find("target_position:y").value);
            assert!(find("target_position").value && !find("target_position").curve);
            println!("BEZIER PROPERTIES PASS vector components offered as curves");
            return Flow::Break(Some(TestInput::Keys("bezier-pick")));
        }
        if self.modes.tracks {
            let (_, properties) = self.animation.properties.as_ref().expect("Godot listed the properties");
            let names: Vec<_> = properties.iter().map(|property| property.name.as_str()).collect();
            assert!(names.contains(&"target_position") && names.contains(&"position"), "{names:?}");
            assert!(!names.contains(&"script"), "objects are not animatable values");
            println!("TRACK PROPERTIES PASS {} properties listed for RayFloor", names.len());
            return Flow::Break(Some(TestInput::Keys("track-property-pick")));
        }
        Flow::Continue(())
    }

    pub(crate) fn on_animation_methods(&mut self, message: payload::AnimationMethods, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationMethods { request, error, methods } = message;
        if self.animation.pending_methods != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_methods = None;
        if let Some(error) = error {
            self.status = error;
        }
        self.animation.methods = Some(methods);
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_animation_key(&mut self, message: payload::AnimationKey, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationKey { request, error, track, key, time, value_kind, labels, values, text, arguments, hint, handle_mode } = message;
        if self.animation.pending_key != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_key = None;
        match error {
            Some(error) => self.status = error,
            None => {
                self.animation.key = Some(animation::KeyInfo { track, key, time, value_kind, labels, values, text, arguments, hint, handle_mode })
            }
        }
        cx.notify();
        if self.modes.values {
            return Flow::Break(self.verify_values_key());
        }
        if self.modes.bezier {
            return Flow::Break(self.verify_bezier_key());
        }
        if self.modes.curves {
            return Flow::Break(self.verify_curves_key());
        }
        Flow::Continue(())
    }

    pub(crate) fn on_animation_clip(&mut self, message: payload::AnimationClip, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationClip { request, error, first, op, resource, library_resource, library, key, new_key, files, before, after } = message;
        if self.animation.pending_keys != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_keys = None;
        let selection = self.selected_paths.as_ref().clone();
        let player = self.animation.player.clone().unwrap_or_default();
        let result = match error {
            Some(error) => Err(error),
            None => {
                let library_id = library_resource
                    .ok_or("Cette bibliothèque d’animations n’est pas enregistrée dans la scène ouverte.".to_owned());
                let resource = resource
                    .ok_or("Cette animation n’est pas enregistrée dans la scène ouverte.".to_owned());
                let files: Vec<_> = files.iter().map(payload::UsedFile::external).collect();
                let change = self.document.with_files(&files, &[&before], |document, text| {
                    let (before, after) = (text(&before), text(&after));
                    match op.as_str() {
                    "settings" if before == after => Err(String::new()),
                    "settings" => resource.and_then(|resource| {
                        document.set_animation_body(&resource, &before, &after, &selection)
                    }),
                    "rename" => resource.and_then(|resource| {
                        let library_id = library_id?;
                        document.rename_animation(
                            &resource, &before, &after, &library_id, &library, &player, &key, &new_key, &selection,
                        )
                    }),
                    "new" if first => document.add_first_animation(&player, &new_key, &after, &selection),
                    "new" | "duplicate" => library_id.and_then(|library_id| {
                        document.edit_animation_library(
                            &library_id, &library, &player,
                            document::ClipEdit::Add { key: &new_key, body: &after },
                            &selection,
                        )
                    }),
                    "delete" => library_id.and_then(|library_id| {
                        document.edit_animation_library(
                            &library_id, &library, &player,
                            document::ClipEdit::Delete { key: &key },
                            &selection,
                        )
                    }),
                    _ => Err("Opération d’animation inconnue.".into()),
                    }
                });
                match change {
                    Err(error) if error.is_empty() => Ok(()),
                    change => change.and_then(|change| self.stage_edit(change)),
                }
            }
        };
        if let Err(error) = result {
            assert!(self.verify.is_none(), "animation edit failed: {error}");
            self.animation.resume = None;
            self.animation.pending_clip = None;
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_animation_tracks(&mut self, message: payload::AnimationTracks, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationTracks { request, error, resource, before, after, track, files } = message;
        if self.animation.pending_keys != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_keys = None;
        let result = match (error, resource) {
            (Some(error), _) => Err(error),
            (None, None) => Err("Cette animation n’est pas enregistrée dans la scène ouverte.".into()),
            (None, Some(_)) if before == after => {
                self.animation.resume = None;
                Ok(())
            }
            (None, Some(resource)) => {
                let selection = self.selected_paths.as_ref().clone();
                let files: Vec<_> = files.iter().map(payload::UsedFile::external).collect();
                self.document
                    .with_files(&files, &[&before], |document, text| document.set_animation_tracks(&resource, &text(&before), &text(&after), &selection))
                    .and_then(|change| self.stage_edit(change))
                    .map(|()| self.animation.retrack = Some(track))
            }
        };
        if let Err(error) = result {
            assert!(self.verify.is_none(), "track edit failed: {error}");
            self.animation.resume = None;
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_animation_keys(&mut self, message: payload::AnimationKeys, cx: &mut Context<Self>) -> Flow {
        let payload::AnimationKeys { request, error, resource, edits, times, select, files } = message;
        if self.animation.pending_keys != Some(request) {
            return Flow::Break(None);
        }
        self.animation.pending_keys = None;
        let result = match (error, resource) {
            (Some(error), _) => Err(error),
            (None, None) => Err("Cette animation n’est pas enregistrée dans la scène ouverte.".into()),
            (None, Some(resource)) => {
                let selection = self.selected_paths.as_ref().clone();
                let files: Vec<_> = files.iter().map(payload::UsedFile::external).collect();
                let replaced: Vec<_> = edits.iter().map(|edit| edit.before.as_str()).collect();
                self.document
                    .with_files(&files, &replaced, |document, text| {
                        let edits: Vec<_> = edits.iter().map(|edit| (edit.track, text(&edit.before), text(&edit.after))).collect();
                        let edits: Vec<_> = edits.iter().map(|(track, before, after)| (*track, before.as_str(), after.as_str())).collect();
                        document.set_animation_keys(&resource, &edits, &selection)
                    })
                    .and_then(|change| self.stage_edit(change))
            }
        };
        match result {
            Ok(()) => {
                self.test.key_times = times;
                self.animation.reselect = Some(select);
            }
            Err(error) => {
                assert!(self.verify.is_none() || self.modes.calls, "key edit failed: {error}");
                self.animation.resume = None;
                self.status = error;
            }
        }
        cx.notify();
        Flow::Continue(())
    }
}
