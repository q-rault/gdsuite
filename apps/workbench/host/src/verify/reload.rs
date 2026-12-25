//! The checks that run when Godot reloads the scene after a test's edit.

use crate::*;

impl Workbench {
    pub(crate) fn verify_bezier_reload(&mut self) -> Option<TestInput> {
        let (_, clip) = self.animation.current().expect("walk is open");
        let tracks = clip.tracks.clone();
        let step = self.test.step;
        self.test.step += 1;
        match step {
            2 => {
                let added = tracks.last().unwrap();
                assert_eq!(
                    (added.path.as_str(), added.kind.as_str(), added.keys.len()),
                    ("Skeleton/RayFloor:target_position:y", "bezier", 0)
                );
                assert_eq!(self.animation.track, Some(tracks.len() - 1));
                println!("BEZIER ADD PASS curve {}", added.path);
                Some(TestInput::Keys("track-key"))
            }
            3 => {
                assert_eq!(tracks.last().unwrap().keys.len(), 1);
                assert_eq!(self.animation.selected, [(tracks.len() - 1, 0)], "the new key is selected");
                assert!(self.animation.pending_key.is_some());
                None
            }
            5 | 7 | 9 => {
                assert!(self.animation.pending_key.is_some(), "the edited key is described again");
                None
            }
            11..=14 => {
                self.history(false);
                None
            }
            15 => {
                assert!(!self.document.dirty(), "undoing every curve edit must restore the file");
                println!("BEZIER UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            16..=19 => {
                self.history(true);
                None
            }
            20 => {
                assert_eq!(tracks.last().unwrap().kind, "bezier");
                self.save();
                assert!(!self.document.dirty());
                println!("BEZIER PASS {}", tracks.len() - 1);
                None
            }
            step => panic!("unexpected bezier reload at step {step}"),
        }
    }

    /// Godot described the curve key during the bezier test.
    pub(crate) fn verify_bezier_key(&mut self) -> Option<TestInput> {
        let info = self.animation.key.clone().expect("Godot did not describe the key");
        let step = self.test.step;
        self.test.step += 1;
        assert_eq!(info.value_kind, "bezier");
        let close = |a: f64, b: f64| (a - b).abs() < 1e-5;
        match step {
            4 => {
                assert_eq!(info.labels.len(), 5);
                assert!(close(info.values[1], -0.25) && close(info.values[3], 0.25), "{:?}", info.values);
                println!("BEZIER KEY PASS value {:.3}, handles {:?}, mode {:?}", info.values[0], &info.values[1..], info.handle_mode);
                Some(TestInput::Keys("bezier-out"))
            }
            6 => {
                assert!(close(info.values[3], 0.5) && close(info.values[1], -0.25), "{:?}", info.values);
                println!("BEZIER HANDLE PASS out handle 0.5 s long");
                Some(TestInput::Keys("bezier-mirror"))
            }
            8 => {
                assert_eq!(info.handle_mode, Some(3));
                println!("BEZIER MODE PASS mirrored, handles {:?}", &info.values[1..]);
                Some(TestInput::Keys("bezier-height"))
            }
            10 => {
                let [_, in_t, in_v, out_t, out_v] = info.values[..] else { panic!("five fields") };
                assert!(close(out_t, 0.5) && close(out_v, 0.2), "{:?}", info.values);
                assert!(close(in_t, -0.5) && close(in_v, -0.2), "a mirrored in handle follows: {:?}", info.values);
                println!("BEZIER MIRROR PASS in handle ({in_t:.2}, {in_v:.2}) mirrors out handle");
                self.history(false);
                None
            }
            step => panic!("unexpected bezier key at step {step}"),
        }
    }

    pub(crate) fn verify_curves_reload(&mut self) -> Option<TestInput> {
        let (_, clip) = self.animation.current().expect("walk is open");
        let tracks = clip.tracks.clone();
        let step = self.test.step;
        self.test.step += 1;
        let curve = tracks.last().unwrap();
        match step {
            2 => {
                assert_eq!((curve.path.as_str(), curve.kind.as_str()), ("Skeleton/RayFloor:target_position:y", "bezier"));
                println!("CURVES ADD PASS curve {}", curve.path);
                Some(TestInput::Keys("track-key"))
            }
            3 | 5 | 7 | 9 | 11 => {
                let keys = if step == 3 { 1 } else { 2 };
                assert_eq!((curve.keys.len(), curve.curve.len()), (keys, keys), "Godot reports each key's value and handles");
                assert_eq!(self.animation.selected, [(tracks.len() - 1, keys - 1)], "the edited key stays selected");
                assert!(self.animation.pending_key.is_some());
                if step == 5 {
                    assert!((curve.keys[1] - 0.8).abs() < clip.step, "{:?}", curve.keys);
                }
                None
            }
            13..=17 => {
                self.history(false);
                None
            }
            18 => {
                assert!(!self.document.dirty(), "undoing every curve edit must restore the file");
                println!("CURVES UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            19..=23 => {
                self.history(true);
                None
            }
            24 => {
                assert_eq!((curve.kind.as_str(), curve.keys.len(), curve.modes.as_slice()), ("bezier", 2, &[0, 3][..]));
                self.save();
                assert!(!self.document.dirty());
                let expected = serde_json::json!({ "track": tracks.len() - 1, "times": curve.keys, "keys": curve.curve });
                println!("CURVES PASS {expected}");
                None
            }
            step => panic!("unexpected curves reload at step {step}"),
        }
    }

    /// Godot described the curve key during the curves test.
    pub(crate) fn verify_curves_key(&mut self) -> Option<TestInput> {
        let info = self.animation.key.clone().expect("Godot did not describe the key");
        let step = self.test.step;
        self.test.step += 1;
        assert_eq!(info.value_kind, "bezier");
        let close = |a: f64, b: f64| (a - b).abs() < 1e-4;
        let expected = self.test.curve.take();
        let matches = |expected: &animation::curves::BezierKey| {
            let [value, in_t, in_v, out_t, out_v] = info.values[..] else { panic!("five fields") };
            close(info.time, expected.time)
                && close(value, expected.value)
                && close(in_t, expected.in_handle[0])
                && close(in_v, expected.in_handle[1])
                && close(out_t, expected.out_handle[0])
                && close(out_v, expected.out_handle[1])
        };
        match step {
            4 => Some(TestInput::Keys("curves-second")),
            6 => Some(TestInput::Keys("curves-key")),
            8 => {
                let expected = expected.expect("the key drag set an expectation");
                assert!(matches(&expected), "Godot moved the key to {} s, {:?}, expected {expected:?}", info.time, info.values);
                println!("CURVES KEY PASS dragged to {:.3} s, value {:.4}", info.time, info.values[0]);
                Some(TestInput::Keys("bezier-mirror"))
            }
            10 => {
                assert_eq!(info.handle_mode, Some(3));
                Some(TestInput::Keys("curves-handle"))
            }
            12 => {
                let expected = expected.expect("the handle drag set an expectation");
                assert!(matches(&expected), "Godot set the handles to {:?}, expected {expected:?}", info.values);
                assert!(close(info.values[3], -info.values[1]) && close(info.values[4], -info.values[2]), "the mirrored out handle follows");
                println!(
                    "CURVES HANDLE PASS in handle ({:.3}, {:.3}), out handle ({:.3}, {:.3}), mode {:?}",
                    info.values[1], info.values[2], info.values[3], info.values[4], info.handle_mode
                );
                self.history(false);
                None
            }
            step => panic!("unexpected curves key at step {step}"),
        }
    }

    pub(crate) fn verify_properties_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            // Each edit reloads the scene, then Godot lists the properties again.
            10..=15 => {
                self.test.props_next = Some(step as u8 - 8);
                None
            }
            16..=20 => {
                self.history(false);
                None
            }
            21 => {
                assert!(!self.document.dirty(), "undoing every property edit must restore the file");
                println!("PROPERTIES UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            22..=26 => {
                self.history(true);
                None
            }
            27 => {
                self.save();
                assert!(!self.document.dirty());
                println!("PROPERTIES PASS");
                None
            }
            step => panic!("unexpected properties reload at step {step}"),
        }
    }

    /// Each step of the tabs test ends when Godot has loaded a scene.
    pub(crate) fn verify_tabs_reload(&mut self) -> Option<TestInput> {
        let hidden = |this: &Self, path: &str| this.nodes.iter().find(|row| row.path == path).and_then(|row| row.visible) == Some(false);
        let step = self.test.step;
        self.test.step += 1;
        match step {
            2 => {
                assert!(self.document.dirty() && hidden(self, "ExtraFloor1"));
                // The last session had the coin open first: its tab is back, loaded when shown.
                assert_eq!(self.tabs.entries.len(), 2);
                assert_eq!(self.tabs.active, 1);
                assert!(self.tabs.entries[0].as_ref().is_some_and(|tab| tab.scene == "coin/coin.tscn"));
                println!("TABS REOPEN PASS the coin tab of the last session is back before the stage");
                self.open_tab(Path::new("coin/coin.tscn")).expect("showing the coin tab");
                None
            }
            3 => {
                assert_eq!(self.scene, "coin/coin.tscn");
                assert_eq!(self.tabs.entries.len(), 2);
                assert!(self.nodes.iter().any(|row| row.path == "Circle"), "Godot shows the coin");
                assert!(!self.document.dirty() && !self.document.can_undo(), "the coin has its own history");
                assert!(self.any_dirty(), "the stage tab keeps its edit");
                println!("TABS OPEN PASS coin.tscn opened next to the modified stage");
                let change = self.document.set_visibility("Circle", false).expect("hiding Circle").expect("Circle was visible");
                self.stage_edit(change).expect("hiding Circle");
                None
            }
            4 => {
                assert!(self.document.dirty() && hidden(self, "Circle"));
                // Saving in this tab writes the coin, and only the coin.
                let stage = std::fs::read_to_string(self.files.absolute(Path::new("stage/stage.tscn")).unwrap()).unwrap();
                self.save();
                let coin = std::fs::read_to_string(self.files.absolute(Path::new("coin/coin.tscn")).unwrap()).unwrap();
                assert!(!self.document.dirty() && coin.contains("visible = false"), "{}", self.status);
                assert!(!stage.contains("visible = false"), "the stage edit stays unsaved");
                println!("TABS SAVE PASS the coin tab saves coin.tscn");
                let change = self.document.set_visibility("GlowSprite", false).expect("hiding GlowSprite").expect("GlowSprite was visible");
                self.stage_edit(change).expect("hiding GlowSprite");
                None
            }
            5 => {
                assert!(self.document.dirty() && hidden(self, "GlowSprite"));
                // The coin's material file changes in this tab, without saving.
                let change = self
                    .document
                    .set_file_property(COIN_MATERIAL, "", "metallic", Some("1.0"), Some("0.5"), &[], &[])
                    .expect("changing coin_material.tres")
                    .expect("metallic was 1.0");
                self.stage_edit(change).expect("changing coin_material.tres");
                None
            }
            6 => {
                assert!(self.document.file_changed(COIN_MATERIAL));
                Some(TestInput::Tabs("stage"))
            }
            7 => {
                assert_eq!(self.scene, "stage/stage.tscn");
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1"], "the stage selection comes back");
                assert!(self.document.dirty() && self.document.can_undo() && hidden(self, "ExtraFloor1"), "the stage keeps its edit");
                println!("TABS SWITCH PASS back to the stage with its selection, its edit and its history");
                // The stage shows the coin tab's version of the file, and cannot change it.
                let preview = std::fs::read_to_string(self.preview.join("coin/coin_material.tres")).unwrap();
                assert!(preview.contains("metallic = 0.5"), "{preview}");
                let change = self
                    .document
                    .set_file_property(COIN_MATERIAL, "", "metallic", Some("1.0"), Some("0.2"), &[], &[])
                    .expect("the stage reads the saved file")
                    .expect("metallic is 1.0 on disk");
                let refused = self.stage_edit(change).expect_err("another tab changed the file");
                assert!(refused.contains("coin/coin.tscn"), "{refused}");
                println!("TABS SHARED PASS the stage shows the coin tab's unsaved coin_material.tres and leaves it to that tab");
                self.history(false);
                None
            }
            8 => {
                assert!(!self.document.dirty() && !hidden(self, "ExtraFloor1"), "undo works in the stage tab only");
                assert!(self.any_dirty(), "the coin tab keeps its edit");
                println!("TABS UNDO PASS the stage history is its own");
                Some(TestInput::Tabs("close-coin"))
            }
            9 => {
                // Closed without saving: the preview has the saved file again.
                let preview = std::fs::read_to_string(self.preview.join("coin/coin_material.tres")).unwrap();
                let saved = std::fs::read_to_string(self.files.absolute(Path::new("coin/coin_material.tres")).unwrap()).unwrap();
                assert_eq!(preview, saved);
                println!("TABS RESTORE PASS closing the coin without saving brings coin_material.tres back to its saved version");
                self.open_tab(Path::new("coin/coin.tscn")).expect("opening the coin again");
                None
            }
            10 => {
                assert_eq!(self.scene, "coin/coin.tscn");
                Some(TestInput::Tabs("stage"))
            }
            11 => {
                assert_eq!(self.scene, "stage/stage.tscn");
                assert!(!self.document.dirty());
                Some(TestInput::Tabs("drag-coin"))
            }
            12 => {
                let text = self.document.text();
                assert!(self.document.dirty() && text.contains("path=\"res://coin/coin.tscn\"") && text.contains("[node name=\"Coin\" parent=\"ExtraFloor1\""), "{text}");
                assert!(self.nodes.iter().any(|row| row.path == "ExtraFloor1/Coin"), "Godot shows the new coin");
                println!("TABS INSTANCE PASS the coin tab dragged onto ExtraFloor1 becomes an instance in the stage");
                self.history(false);
                None
            }
            13 => {
                assert!(!self.document.dirty(), "undo removes the instance");
                self.save();
                println!("TABS PASS");
                None
            }
            step => panic!("unexpected tabs reload at step {step}"),
        }
    }

    pub(crate) fn verify_resources_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            10..=12 => {
                self.test.props_next = Some(step as u8 - 8);
                None
            }
            13 | 14 => {
                self.history(false);
                None
            }
            15 => {
                assert!(!self.document.dirty(), "undoing every edit must restore the file");
                println!("{} UNDO PASS the scene text is back to the saved file", if self.modes.instances { "INSTANCES" } else { "RESOURCES" });
                self.history(true);
                None
            }
            16 | 17 => {
                self.history(true);
                None
            }
            18 if self.modes.instances => {
                let error = self.drop_scene_file_on_node(Path::new("coin/coin.tscn"), "Coin/Circle").unwrap_err();
                assert!(error.contains("n’appartient pas"), "{error}");
                let scene = self.scene.clone();
                let error = self.drop_scene_file_on_node(Path::new(&scene), "ExtraFloor1").unwrap_err();
                assert!(error.contains("elle-même"), "{error}");
                println!("INSTANCES TREE REJECT PASS an instance child and the open scene were refused");
                self.drop_scene_file_on_node(Path::new("cycle_outer.tscn"), "ExtraFloor1").unwrap();
                None
            }
            19 if self.modes.instances => {
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1/Coin2"]);
                assert!(self.nodes.iter().any(|node| node.path == "ExtraFloor1/Coin2/Circle"));
                println!("INSTANCES TREE ADD PASS Coin2 instanced under ExtraFloor1 and selected");
                self.history(false);
                None
            }
            20 if self.modes.instances => {
                assert_eq!(self.selected_paths.as_slice(), ["Coin"]);
                assert!(!self.nodes.iter().any(|node| node.path == "ExtraFloor1/Coin2"));
                println!("INSTANCES TREE UNDO PASS the child is gone and the selection is restored");
                self.history(true);
                None
            }
            21 if self.modes.instances => {
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1/Coin2"]);
                self.save();
                assert!(!self.document.dirty());
                println!("INSTANCES TREE REDO PASS the child is selected and saved");
                println!("INSTANCES PASS");
                None
            }
            18 => {
                self.save();
                assert!(!self.document.dirty());
                println!("{} PASS", if self.modes.instances { "INSTANCES" } else { "RESOURCES" });
                None
            }
            step => panic!("unexpected resources reload at step {step}"),
        }
    }

    pub(crate) fn verify_inherited_listed(&mut self, stage: u8) -> Option<TestInput> {
        assert_eq!(self.properties.path.as_deref(), Some("Circle"));
        assert!(self.nodes.iter().any(|row| row.path == "Circle" && row.inherited && !row.local));
        assert!(self.nodes.iter().any(|row| row.path == "Circle/Local" && row.local && !row.inherited));
        let margin = self.properties.groups.iter().flat_map(|group| &group.properties)
            .find(|property| property.name == "extra_cull_margin").expect("Circle has a margin");
        assert!(margin.editable);
        let overridden = matches!(stage, 2 | 4 | 6..=8);
        assert_eq!(margin.value.as_f64(), Some(if overridden { 2.5 } else { 0. }));
        let text = self.document.text();
        assert_eq!(text.contains("[node name=\"Circle\" parent=\".\" index=\"0\" unique_id=563892935]"), overridden, "{text}");
        assert_eq!(text.contains("parent_id_path=PackedInt32Array(563892935)"), !overridden, "{text}");
        self.test.step = usize::from(stage);
        match stage {
            1 => Some(TestInput::Properties("margin")),
            2 => Some(TestInput::Properties("margin-revert")),
            3 => {
                assert!(!self.document.dirty(), "{text}");
                Some(TestInput::Shortcut("cmd-z"))
            }
            4 => {
                assert!(self.document.save().expect("save the override"));
                Some(TestInput::Shortcut("cmd-shift-z"))
            }
            5 => {
                // Leave the override on disk for an independent Godot to reopen.
                Some(TestInput::Shortcut("cmd-z"))
            }
            6 => {
                assert!(!self.document.dirty());
                let pose = self.pose.expect("the inherited node has a transform");
                self.test.start = Some(pose);
                let mut position = pose.position;
                position[0] += 1.;
                self.set_transform(Component::Position, position);
                None
            }
            7 => {
                assert!(text.contains("transform = Transform3D(") && self.document.dirty(), "{text}");
                let pose = self.test.start.expect("the original inherited transform");
                self.set_transform(Component::Position, pose.position);
                None
            }
            8 => {
                assert!(!text.contains("transform =") && !self.document.dirty(), "{text}");
                Some(TestInput::Properties("inherit-create"))
            }
            _ => panic!("unexpected inherited test stage {stage}"),
        }
    }

    /// Godot listed the properties of the selection during the instances test.
    pub(crate) fn verify_instances_listed(&mut self, stage: u8) -> Option<TestInput> {
        if stage == 1 {
            // ExtraFloor1 is selected first: now drop a coin in the 3D view.
            self.test.step = 10;
            return Some(TestInput::Properties("instance-drop"));
        }
        assert_eq!(self.properties.path.as_deref(), Some("Coin"), "the new instance is selected");
        let pickable = self
            .properties
            .groups
            .iter()
            .flat_map(|group| group.properties.iter())
            .find(|property| property.name == "input_ray_pickable")
            .cloned()
            .expect("input_ray_pickable is listed");
        let coin = self.document.text().split("[node name=\"Coin\" parent=\".\"").nth(1).expect("the coin section").to_owned();
        let coin = coin.split("\n[").next().unwrap().to_owned();
        match stage {
            2 => {
                assert!(coin.contains("instance=ExtResource(") && coin.contains("transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1,"), "{coin}");
                // The coin scene sets false; the class default is true.
                assert!(pickable.editable && pickable.value == serde_json::json!(false), "{pickable:?}");
                println!("INSTANCES ADD PASS Coin instanced, its root editable");
                Some(TestInput::Properties("pickable-on"))
            }
            3 => {
                assert!(pickable.value == serde_json::json!(true) && coin.contains("input_ray_pickable = true"), "{coin}");
                println!("INSTANCES OVERRIDE PASS input_ray_pickable overridden");
                Some(TestInput::Properties("pickable-off"))
            }
            4 => {
                assert!(pickable.value == serde_json::json!(false) && !coin.contains("input_ray_pickable"), "{coin}");
                println!("INSTANCES REVERT PASS back to the coin scene's value, the override is gone");
                self.history(false);
                None
            }
            stage => panic!("unexpected instances stage {stage}"),
        }
    }

    /// Godot listed the properties of ExtraFloor1 during the resources test.
    pub(crate) fn verify_resources_listed(&mut self, stage: u8) -> Option<TestInput> {
        let find = |name: &str| {
            fn search<'a>(properties: &'a [properties::NodeProperty], name: &str) -> Option<&'a properties::NodeProperty> {
                properties.iter().find_map(|property| (property.name == name).then_some(property).or_else(|| search(&property.children, name)))
            }
            self.properties
                .groups
                .iter()
                .find_map(|group| search(&group.properties, name))
                .cloned()
                .unwrap_or_else(|| panic!("{name} is not listed"))
        };
        let material = find("material_override");
        match stage {
            1 => {
                assert!(material.kind == "resource" && !material.embedded && material.editable, "{material:?}");
                assert!(material.choices.iter().any(|class| class == "StandardMaterial3D"), "{:?}", material.choices);
                // The mesh is a file of the project: it shows, but does not open here.
                let mesh = find("mesh");
                assert!(mesh.kind == "resource" && !mesh.embedded && !mesh.editable && mesh.text == "floor.res", "{mesh:?}");
                // The orange selection highlight belongs to the preview, not to the scene.
                let overlay = find("material_overlay");
                assert!(overlay.text == "Vide" && overlay.editable, "{overlay:?}");
                println!("RESOURCES LIST PASS empty material offers {}", material.choices.join(", "));
                // Like a user, frame the floor first so the new material shows in the view.
                self.frame_view();
                self.test.step = 10;
                Some(TestInput::Properties("material-new"))
            }
            2 => {
                assert!(material.embedded && material.text == "StandardMaterial3D", "{material:?}");
                assert!(self.properties.expanded.contains("material_override"), "the new material opens");
                let albedo = find("material_override›albedo_color");
                let metallic = find("material_override›metallic");
                assert!(albedo.kind == "color" && albedo.editable, "{albedo:?}");
                assert!(metallic.kind == "float" && metallic.editable, "{metallic:?}");
                println!("RESOURCES NEW PASS StandardMaterial3D with {} properties", material.children.len());
                Some(TestInput::Properties("albedo"))
            }
            3 => {
                let albedo = find("material_override›albedo_color");
                assert_eq!(albedo.components(), [1., 0., 0., 1.], "{albedo:?}");
                println!("RESOURCES COLOR PASS albedo_color is #FF0000");
                Some(TestInput::Properties("metallic"))
            }
            4 => {
                let metallic = find("material_override›metallic");
                assert!((metallic.number().unwrap() - 0.5).abs() < 1e-6, "{metallic:?}");
                println!("RESOURCES NUMBER PASS metallic is 0.5");
                self.history(false);
                None
            }
            stage => panic!("unexpected resources stage {stage}"),
        }
    }

    /// Godot listed the properties of ExtraFloor1 during the properties test.
    pub(crate) fn verify_properties_listed(&mut self, stage: u8) -> Option<TestInput> {
        let find = |name: &str| {
            self.properties
                .groups
                .iter()
                .flat_map(|group| group.properties.iter())
                .find(|property| property.name == name)
                .cloned()
                .unwrap_or_else(|| panic!("{name} is not listed"))
        };
        let cast = find("cast_shadow");
        let margin = find("extra_cull_margin");
        let speed = find("speed");
        let mood = find("mood");
        match stage {
            1 => {
                let names: Vec<_> = self.properties.groups.iter().map(|group| group.name.as_str()).collect();
                assert!(names.contains(&"GeometryInstance3D") && names.contains(&"MeshInstance3D"), "{names:?}");
                assert!(cast.kind == "enum" && cast.editable && cast.value == serde_json::json!(1), "{cast:?}");
                assert!(margin.kind == "float" && margin.editable, "{margin:?}");
                // The detached script still shows its exported variables, in their own open section.
                let script = self.properties.groups.iter().find(|group| group.script).expect("the script section is listed");
                assert_eq!(script.name, "workbench_exports.gd");
                assert!(self.properties.open.contains(&script.name), "{:?}", self.properties.open);
                assert!(speed.kind == "float" && speed.editable && speed.number() == Some(2.0), "{speed:?}");
                assert!(mood.kind == "enum" && mood.editable && mood.options.len() == 2, "{mood:?}");
                let target = find("target");
                assert!(target.kind == "nodepath" && target.editable && target.group == "Cible", "{target:?}");
                let all: Vec<_> = self.properties.groups.iter().flat_map(|group| group.properties.iter()).collect();
                assert!(!all.iter().any(|property| property.name == "position" || property.name == "transform"));
                println!(
                    "PROPERTIES LIST PASS {} classes, {} properties, {} editable",
                    names.len(),
                    all.len(),
                    all.iter().filter(|property| property.editable).count()
                );
                // Reloads are counted from 10, after the steps of the first frame.
                self.test.step = 10;
                Some(TestInput::Properties("cast-off"))
            }
            2 => {
                assert_eq!(cast.value, serde_json::json!(0));
                println!("PROPERTIES ENUM PASS cast_shadow is Off");
                Some(TestInput::Properties("margin"))
            }
            3 => {
                assert!((margin.number().unwrap() - 2.5).abs() < 1e-6, "{margin:?}");
                println!("PROPERTIES NUMBER PASS extra_cull_margin is 2.5");
                Some(TestInput::Properties("cast-on"))
            }
            4 => {
                assert_eq!(cast.value, serde_json::json!(1));
                assert!(self.document.dirty());
                println!("PROPERTIES DEFAULT PASS cast_shadow is back to its default");
                Some(TestInput::Properties("speed"))
            }
            5 => {
                assert!((speed.number().unwrap() - 3.5).abs() < 1e-6, "{speed:?}");
                println!("PROPERTIES SCRIPT NUMBER PASS speed is 3.5");
                Some(TestInput::Properties("mood-angry"))
            }
            6 => {
                assert_eq!(mood.value, serde_json::json!(1));
                println!("PROPERTIES SCRIPT ENUM PASS mood is ANGRY");
                Some(TestInput::Properties("mood-calm"))
            }
            7 => {
                assert_eq!(mood.value, serde_json::json!(0));
                println!("PROPERTIES SCRIPT DEFAULT PASS mood is back to its default");
                self.history(false);
                None
            }
            stage => panic!("unexpected properties stage {stage}"),
        }
    }

    pub(crate) fn verify_player_reload(&mut self) -> Option<TestInput> {
        let players = self.animation.players.clone();
        let step = self.test.step;
        self.test.step += 1;
        match step {
            1 => {
                let [player] = players.as_slice() else { panic!("one player expected, got {}", players.len()) };
                assert_eq!(player.path, "AnimationPlayer");
                assert!(player.libraries.is_empty() && player.animations.is_empty());
                assert!(self.selected_paths.is_empty(), "the selection stays as it was");
                assert_eq!(self.animation.player.as_deref(), Some("AnimationPlayer"), "the panel opens the new player");
                println!("PLAYER ADD PASS empty AnimationPlayer at the scene root");
                Some(TestInput::Keys("player-clip"))
            }
            2 => {
                let player = &players[0];
                let [library] = player.libraries.as_slice() else { panic!("one library expected") };
                assert!(library.name.is_empty() && library.resource.is_some(), "the default library is saved in the scene");
                assert_eq!(player.animations.iter().map(|clip| clip.name.as_str()).collect::<Vec<_>>(), ["apparition"]);
                assert_eq!(self.animation.clip.as_deref(), Some("apparition"));
                assert!(self.keys_editable(), "the first animation is editable");
                println!("PLAYER LIBRARY PASS default library with apparition");
                self.history(false);
                None
            }
            3 => {
                assert!(players[0].libraries.is_empty());
                self.history(false);
                None
            }
            4 => {
                assert!(players.is_empty() && !self.document.dirty(), "undo restores the saved file");
                println!("PLAYER UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            5 => {
                self.history(true);
                None
            }
            6 => {
                assert_eq!(players[0].animations.len(), 1);
                self.save();
                assert!(!self.document.dirty());
                println!("PLAYER PASS");
                None
            }
            step => panic!("unexpected player reload at step {step}"),
        }
    }

    pub(crate) fn verify_clips_reload(&mut self) -> Option<TestInput> {
        let player = self.animation.players.iter().find(|player| Some(&player.path) == self.verify.as_ref()).unwrap();
        let names: Vec<String> = player.animations.iter().map(|clip| clip.name.clone()).collect();
        let clip = |name: &str| player.animations.iter().find(|clip| clip.name == name).cloned();
        let open = self.animation.clip.clone();
        let step = self.test.step;
        self.test.step += 1;
        match step {
            2 => {
                let created = clip("saut").expect("saut was created");
                assert_eq!((open.as_deref(), created.tracks.len(), created.length), (Some("saut"), 0, 1.0));
                println!("CLIP NEW PASS saut is open, empty, 1 s long");
                Some(TestInput::Keys("clip-length"))
            }
            3 => {
                assert!((clip("saut").unwrap().length - 0.5).abs() < 1e-6);
                println!("CLIP LENGTH PASS 0.5 s");
                Some(TestInput::Keys("clip-loop"))
            }
            4 => {
                assert_eq!(clip("saut").unwrap().loop_mode, 1);
                println!("CLIP LOOP PASS linear loop");
                Some(TestInput::Keys("clip-rename"))
            }
            5 => {
                assert!(clip("saut").is_none() && clip("bond").is_some());
                assert_eq!(open.as_deref(), Some("bond"));
                println!("CLIP RENAME PASS saut is now bond");
                Some(TestInput::Keys("clip-duplicate"))
            }
            6 => {
                let (copy, walk) = (clip("marche").expect("marche was created"), clip("walk").unwrap());
                assert_eq!((copy.tracks.len(), copy.length), (walk.tracks.len(), walk.length));
                assert_eq!(open.as_deref(), Some("marche"));
                println!("CLIP DUPLICATE PASS marche copies walk's {} tracks", walk.tracks.len());
                Some(TestInput::Keys("clip-delete"))
            }
            7 => {
                assert!(clip("idle").is_none());
                println!("CLIP DELETE PASS idle is gone");
                self.history(false);
                None
            }
            8..=12 => {
                self.history(false);
                None
            }
            13 => {
                assert!(!self.document.dirty(), "undoing every animation edit must restore the file");
                assert!(clip("idle").is_some() && clip("bond").is_none() && clip("marche").is_none());
                println!("CLIP UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            14..=18 => {
                self.history(true);
                None
            }
            19 => {
                self.save();
                assert!(!self.document.dirty());
                println!("CLIPS PASS {}", serde_json::json!(names));
                None
            }
            step => panic!("unexpected clips reload at step {step}"),
        }
    }

    pub(crate) fn verify_tracks_reload(&mut self) -> Option<TestInput> {
        let (_, clip) = self.animation.current().expect("walk is open");
        let tracks = clip.tracks.clone();
        let original = self.test.track_paths.clone();
        let step = self.test.step;
        self.test.step += 1;
        let new = "Skeleton/RayFloor";
        match step {
            2 => {
                assert_eq!(tracks.len(), original.len() + 1);
                let added = tracks.last().unwrap();
                assert_eq!((added.path.as_str(), added.kind.as_str(), added.keys.len()), (new, "position", 0));
                assert_eq!(self.animation.track, Some(original.len()), "the new track is selected");
                println!("TRACK ADD PASS position track {} at index {}", added.path, original.len());
                Some(TestInput::Keys("track-key"))
            }
            3 => {
                assert_eq!(tracks.last().unwrap().keys.len(), 1);
                println!("TRACK KEY PASS first key holds the node's own position");
                Some(TestInput::Keys("track-interp"))
            }
            4 => {
                assert_eq!(tracks.last().unwrap().interp, 0);
                println!("TRACK INTERP PASS nearest");
                Some(TestInput::Keys("track-up"))
            }
            5 => {
                let index = original.len() - 1;
                assert_eq!((tracks[index].path.as_str(), self.animation.track), (new, Some(index)));
                assert_eq!(tracks[index + 1].path, original[index]);
                println!("TRACK MOVE PASS the new track moved up to index {index}");
                Some(TestInput::Keys("track-remove"))
            }
            6 => {
                assert_eq!(tracks.len(), original.len());
                assert_eq!(tracks[0].path, original[1]);
                assert_eq!(self.animation.track, Some(0));
                println!("TRACK REMOVE PASS the first track is gone and the others moved up");
                self.history(false);
                None
            }
            7..=10 => {
                self.history(false);
                None
            }
            11 => {
                assert!(!self.document.dirty(), "undoing every track edit must restore the file");
                assert_eq!(tracks.iter().map(|track| track.path.clone()).collect::<Vec<_>>(), original);
                println!("TRACK UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            12..=15 => {
                self.history(true);
                None
            }
            16 => {
                assert_eq!(tracks.len(), original.len());
                Some(TestInput::Keys("track-property"))
            }
            17 => {
                let added = tracks.last().unwrap();
                let property = format!("{new}:target_position");
                assert_eq!((added.path.as_str(), added.kind.as_str(), added.keys.len()), (property.as_str(), "value", 0));
                assert_eq!(self.animation.track, Some(tracks.len() - 1), "the property track is selected");
                assert!(!self.animation.add_menu, "the new-track row closes");
                println!("TRACK PROPERTY PASS value track {}", added.path);
                Some(TestInput::Keys("track-key"))
            }
            18 => {
                assert_eq!(tracks.last().unwrap().keys.len(), 1);
                self.save();
                assert!(!self.document.dirty());
                let paths: Vec<_> = tracks.iter().map(|track| track.path.clone()).collect();
                let index = paths.iter().position(|path| path == new).unwrap();
                println!(
                    "TRACKS PASS {}",
                    serde_json::json!({"paths": paths, "new": index, "interp": tracks[index].interp, "property": paths.len() - 1})
                );
                None
            }
            step => panic!("unexpected tracks reload at step {step}"),
        }
    }

    /// Godot described the selected key during the values test.
    pub(crate) fn verify_values_key(&mut self) -> Option<TestInput> {
        let info = self.animation.key.clone().expect("Godot did not describe the key");
        let step = self.test.step;
        self.test.step += 1;
        match step {
            1 => {
                assert_eq!((info.track, info.key, info.value_kind.as_str()), (0, 2, "number"));
                assert_eq!(info.labels, ["X", "Y", "Z"]);
                println!("KEY SELECT PASS key 3 at {:.4} s, Y = {:.4}", info.time, info.values[1]);
                Some(TestInput::Keys("value"))
            }
            3 => {
                assert_eq!(info.key, 2, "the edited key stays selected");
                assert!((info.values[1] - 0.75).abs() < 1e-6, "Y is {}", info.values[1]);
                println!("KEY VALUE PASS Y = 0.75");
                Some(TestInput::Keys("time"))
            }
            5 => {
                assert!((info.time - 0.05).abs() < 1e-6, "time is {}", info.time);
                assert!((info.values[1] - 0.75).abs() < 1e-6);
                println!("KEY TIME PASS key moved to 0.05 s with its value");
                self.test.values_key = Some((info.key, info.values.clone()));
                self.test.key_times = self.animation.current().unwrap().1.tracks[0].keys.clone();
                self.history(false);
                None
            }
            step => panic!("unexpected key description at step {step}"),
        }
    }

    pub(crate) fn verify_values_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            // The key is selected again and Godot describes it next.
            2 | 4 => {
                assert!(self.document.dirty());
                assert_eq!(self.animation.selected, [(0, 2)], "the edited key stays selected");
                assert!(self.animation.pending_key.is_some());
                None
            }
            6 => {
                self.history(false);
                None
            }
            7 => {
                assert!(!self.document.dirty(), "undoing both key edits must restore the file");
                println!("KEY UNDO PASS the scene text is back to the saved file");
                self.history(true);
                None
            }
            8 => {
                self.history(true);
                None
            }
            9 => {
                let times = self.animation.current().unwrap().1.tracks[0].keys.clone();
                assert_eq!(times, self.test.key_times, "redo must restore the edited keys");
                self.save();
                assert!(!self.document.dirty());
                let (key, value) = self.test.values_key.clone().unwrap();
                println!("KEY VALUES PASS {}", serde_json::json!({"times": times, "key": key, "value": value}));
                None
            }
            step => panic!("unexpected values reload at step {step}"),
        }
    }

    pub(crate) fn verify_keys_reload(&mut self) -> Option<TestInput> {
        let clip = self.animation.current().unwrap().1;
        let times = clip.tracks[0].keys.clone();
        let rotation = clip.tracks[1].keys.clone();
        let step_length = clip.step;
        let original = std::mem::take(&mut self.test.key_times);
        let step = self.test.step;
        self.test.step += 1;
        match step {
            1 => {
                assert!(self.document.dirty());
                println!("KEYS DELETE PASS {} keys left", times.len());
                Some(TestInput::Keys("move"))
            }
            2 => {
                println!("KEYS MOVE PASS second key now at {:.4} s", times[2]);
                Some(TestInput::Keys("insert"))
            }
            3 => {
                println!("KEYS INSERT PASS {} keys", times.len());
                self.test.multi = Some((times[6], rotation[6], times.len(), rotation.len()));
                Some(TestInput::Keys("multi"))
            }
            4 => {
                let (position_time, rotation_time, positions, rotations) = self.test.multi.take().unwrap();
                // Each key lands on its neighbour one step later and replaces it.
                assert_eq!((times.len(), rotation.len()), (positions - 1, rotations - 1));
                let selected = self.animation.selected.clone();
                assert_eq!(selected.len(), 2, "both moved keys stay selected");
                let (moved_position, moved_rotation) = (times[selected[0].1], rotation[selected[1].1]);
                assert!((moved_position - position_time - step_length).abs() < 1e-4);
                assert!((moved_rotation - rotation_time - step_length).abs() < 1e-4);
                println!("KEYS MULTI PASS keys on two tracks moved together to {moved_position:.4} s");
                self.test.key_times = times;
                self.history(false);
                None
            }
            5..=7 => {
                self.test.key_times = original;
                self.history(false);
                None
            }
            8 => {
                assert!(!self.document.dirty(), "undoing every key edit must restore the file");
                println!("KEYS UNDO PASS the scene text is back to the saved file");
                self.test.key_times = original;
                self.history(true);
                None
            }
            9..=11 => {
                self.test.key_times = original;
                self.history(true);
                None
            }
            12 => {
                assert_eq!(times, original, "redo must restore the edited keys");
                self.save();
                assert!(!self.document.dirty());
                println!("KEYS PASS {}", serde_json::json!(times));
                None
            }
            step => panic!("unexpected key reload at step {step}"),
        }
    }

    pub(crate) fn verify_animation_probe(&mut self, time: f64, applied: usize, changed: usize) -> Option<TestInput> {
        if !self.modes.animation {
            return None;
        }
        let length = self.animation.current().map_or(0., |(_, clip)| clip.length);
        match self.test.step {
            1 => {
                assert!((time - length / 2.).abs() < length * 0.05, "scrubbed to {time} of {length}");
                assert!(applied > 0 && changed > 0, "{applied} tracks applied, {changed} values changed");
                println!("ANIMATION SCRUB PASS {applied} tracks posed at {time:.2} s");
                self.test.step = 2;
                Some(TestInput::AnimationButtons(&["play"]))
            }
            2 => {
                self.test.animation_probes += 1;
                if self.test.animation_probes < 15 {
                    return None;
                }
                assert!(self.animation.playing.is_some());
                println!("ANIMATION PLAY PASS {} frames while playing", self.test.animation_probes);
                self.test.step = 3;
                Some(TestInput::AnimationButtons(&["pause", "stop"]))
            }
            4 => {
                assert!(changed > 0);
                self.test.step = 5;
                let node = self
                    .nodes
                    .iter()
                    .find(|row| row.spatial && row.path != ".")
                    .map(|row| row.path.clone())
                    .unwrap();
                self.select(&node, false);
                assert!(!self.animation.previewing);
                None
            }
            _ => None,
        }
    }

    pub(crate) fn verify_create_reload(&mut self) -> Option<TestInput> {
        self.test.step += 1;
        let expected = self.test.create_position.unwrap();
        let created = self.test.step != 4;
        let chosen = if created { "Cube" } else { "ExtraFloor1" };
        assert_eq!(self.selected_paths.as_slice(), [chosen]);
        assert_eq!(self.document.dirty(), created);
        assert_eq!(
            self.nodes
                .iter()
                .any(|node| node.path == "Cube" && node.class == "MeshInstance3D"),
            created
        );
        if created {
            assert!(self.editable(self.component));
            assert!(
                self.pose
                    .unwrap()
                    .position
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| (a - b).abs() < 0.0001)
            );
        }
        match self.test.step {
            3 => Some(TestInput::Shortcut("cmd-z")),
            4 => {
                assert!(!self.document.can_undo() && self.document.can_redo());
                Some(TestInput::Shortcut("cmd-shift-z"))
            }
            5 => {
                assert!(self.document.save().expect("could not save created cube"));
                println!("CREATE PASS {}", serde_json::json!(expected));
                None
            }
            _ => panic!("unexpected creation reload"),
        }
    }

    pub(crate) fn verify_delete_reload(&mut self) -> Option<TestInput> {
        self.test.step += 1;
        let deleted = self.test.step != 5;
        let expected: &[&str] = if deleted {
            &[]
        } else {
            &["ExtraFloor1", "ExtraFloor2"]
        };
        assert_eq!(self.selected_paths.as_slice(), expected);
        assert_eq!(self.document.dirty(), deleted);
        for path in [
            "ExtraFloor1",
            "ExtraFloor1/DupProbe",
            "ExtraFloor2",
            "ExtraFloor2/DupInstance/Limb",
        ] {
            assert_eq!(self.nodes.iter().any(|node| node.path == path), !deleted);
        }
        assert!(self.nodes.iter().any(|node| node.path == "Label3D"));
        match self.test.step {
            4 => Some(TestInput::Shortcut("cmd-z")),
            5 => {
                assert!(!self.document.can_undo() && self.document.can_redo());
                Some(TestInput::Shortcut("cmd-shift-z"))
            }
            6 => {
                assert!(self.document.can_undo() && !self.document.can_redo());
                assert!(
                    self.document
                        .save()
                        .expect("could not save scene after deletion")
                );
                println!("DELETE PASS");
                None
            }
            _ => panic!("unexpected deletion reload"),
        }
    }

    pub(crate) fn verify_reparent_reload(&mut self, pose: Pose) -> Option<TestInput> {
        self.test.step += 1;
        let moved = self.test.step != 3;
        let path = if moved { "ExtraFloor2/ExtraFloor1" } else { "ExtraFloor1" };
        assert_eq!(self.selected_paths.as_slice(), [path]);
        assert!(self.nodes.iter().any(|node| node.path == path));
        let before = self.test.start.expect("original world pose missing");
        for (old, new) in before.basis.into_iter().chain(before.position)
            .zip(pose.basis.into_iter().chain(pose.position))
        {
            assert!((old - new).abs() < 0.00001, "world transform changed");
        }
        assert_eq!(self.document.dirty(), moved);
        match self.test.step {
            2 => {
                println!("REPARENT TRANSFORM PASS");
                Some(TestInput::Shortcut("cmd-z"))
            }
            3 => {
                assert!(!self.document.can_undo() && self.document.can_redo());
                println!("REPARENT UNDO PASS");
                Some(TestInput::Shortcut("cmd-shift-z"))
            }
            4 => {
                assert!(self.document.can_undo() && !self.document.can_redo());
                assert!(self.document.save().expect("could not save reparented scene"));
                println!("REPARENT PASS");
                None
            }
            _ => panic!("unexpected reparent reload"),
        }
    }

    pub(crate) fn verify_rename_reload(&mut self) -> Option<TestInput> {
        self.test.step += 1;
        let renamed = self.test.step != 4;
        let name = if renamed {
            "Plancher Nord"
        } else {
            "ExtraFloor1"
        };
        assert_eq!(self.selected_paths.as_slice(), [name]);
        assert!(
            self.nodes
                .iter()
                .any(|node| node.path == format!("{name}/DupProbe"))
        );
        assert_eq!(self.document.dirty(), renamed);
        match self.test.step {
            3 => Some(TestInput::Shortcut("cmd-z")),
            4 => {
                assert!(!self.document.can_undo() && self.document.can_redo());
                Some(TestInput::Menu(commands::Command::Redo))
            }
            5 => {
                assert!(self.document.save().expect("could not save renamed scene"));
                println!("RENAME PASS");
                None
            }
            _ => panic!("unexpected rename reload"),
        }
    }

    pub(crate) fn verify_duplicate_reload(&mut self) -> Option<TestInput> {
        if !self.modes.duplicate {
            return None;
        }
        self.test.step += 1;
        let copies = self.test.step != 5;
        let expected = if copies {
            ["ExtraFloor1Copy", "ExtraFloor2Copy"]
        } else {
            ["ExtraFloor1", "ExtraFloor2"]
        };
        assert_eq!(self.selected_paths.as_slice(), expected);
        assert!(self.group_editable);
        assert_eq!(self.document.dirty(), copies);
        assert_eq!(
            self.nodes
                .iter()
                .any(|node| node.path == "ExtraFloor1Copy/DupProbe"),
            copies
        );
        match self.test.step {
            4 => Some(TestInput::Shortcut("cmd-z")),
            5 => {
                assert!(!self.document.can_undo() && self.document.can_redo());
                Some(TestInput::Shortcut("cmd-shift-z"))
            }
            6 => {
                assert!(self.document.can_undo() && !self.document.can_redo());
                assert!(
                    self.document
                        .save()
                        .expect("could not save duplicated scene")
                );
                println!("DUPLICATE PASS");
                None
            }
            _ => panic!("unexpected duplicate reload"),
        }
    }

    pub(crate) fn verify_optics_reload(&mut self) -> Option<TestInput> {
        use Property::*;
        let values = self
            .nodes
            .iter()
            .find(|row| row.path == self.selection)
            .unwrap()
            .optics
            .as_ref()
            .unwrap()
            .fields();
        let value = |key| {
            values
                .iter()
                .find_map(|&(property, value)| (property == key).then_some(value))
                .unwrap()
        };
        let check_number = |key, expected: f64| {
            let PropertyValue::Number(actual) = value(key) else {
                panic!("expected numeric property")
            };
            assert!((actual - expected).abs() < 0.0001);
        };
        let step = self.test.step;
        self.test.step += 1;
        Some(match step {
            2 => {
                check_number(Energy, 2.5);
                TestInput::Optic(Color, Some("#FF0080"))
            }
            3 => {
                let PropertyValue::Color(rgba) = value(Color) else {
                    panic!("expected a color")
                };
                assert_eq!(optics::color_swatch(rgba), 0xff0080);
                assert!((rgba[3] - 0.5).abs() < 0.0001);
                TestInput::Optic(Shadows, None)
            }
            4 => {
                assert_eq!(value(Shadows), PropertyValue::Toggle(true));
                TestInput::Shortcut("cmd-z")
            }
            5 => {
                assert_eq!(value(Shadows), PropertyValue::Toggle(false));
                TestInput::Shortcut("cmd-shift-z")
            }
            6 => {
                assert_eq!(value(Shadows), PropertyValue::Toggle(true));
                self.select("OpticsCamera", false);
                return None;
            }
            8 => {
                assert_eq!(self.camera_view.as_deref(), Some("OpticsCamera"));
                check_number(Fov, 60.);
                TestInput::Optic(Projection, None)
            }
            9 => {
                assert_eq!(self.camera_view.as_deref(), Some("OpticsCamera"));
                assert_eq!(value(Projection), PropertyValue::Projection(1));
                TestInput::Optic(Size, Some("14"))
            }
            10 => {
                check_number(Size, 14.);
                TestInput::Optic(Near, Some("0.25"))
            }
            11 => {
                check_number(Near, 0.25);
                TestInput::Optic(Far, Some("125"))
            }
            12 => {
                check_number(Far, 125.);
                assert!(self.document.save().expect("optics could not be saved"));
                return Some(TestInput::Escape);
            }
            _ => panic!("unexpected optics reload step {step}"),
        })
    }
}
