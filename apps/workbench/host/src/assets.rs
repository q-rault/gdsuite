//! The properties test on resource files of the project: a material file
//! dropped from Fichiers, emptied again, then a texture dropped into a new
//! embedded material, saved as a file of its own, which opens and changes:
//! a color, a texture dropped inside it, and a new resource inside it.

use crate::{TestInput, Workbench, properties::NodeProperty};

const MATERIAL: &str = "res://stage/floor_material.tres";

impl Workbench {
    fn asset_property(&self, name: &str) -> NodeProperty {
        fn search<'a>(properties: &'a [NodeProperty], name: &str) -> Option<&'a NodeProperty> {
            properties.iter().find_map(|property| (property.name == name).then_some(property).or_else(|| search(&property.children, name)))
        }
        self.properties
            .groups
            .iter()
            .find_map(|group| search(&group.properties, name))
            .cloned()
            .unwrap_or_else(|| panic!("{name} is not listed"))
    }

    /// Each scene reload of the test: nine edits, nine undos, nine redos, then the save.
    pub(super) fn verify_assets_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            10..=18 => self.test.props_next = Some(step as u8 - 8),
            19..=26 => self.history(false),
            27 => {
                assert!(!self.document.dirty(), "undoing every edit must restore the files");
                let file = self.document.file_text(MATERIAL).unwrap();
                assert!(!file.contains("albedo_color") && !file.contains("tiles_rough") && !file.contains("next_pass"), "the material file is back too");
                println!("ASSETS UNDO PASS the scene text and the material file are back to the saved files");
                self.history(true);
            }
            28..=35 => self.history(true),
            36 => {
                let file = self.document.file_text(MATERIAL).unwrap();
                assert!(file.contains("albedo_color = Color(1, 0, 0, 1)") && file.contains("tiles_rough.webp") && file.contains("next_pass = SubResource("), "redo writes the file again");
                self.save();
                assert!(!self.document.dirty(), "{}", self.status);
                println!("ASSETS PASS");
            }
            step => panic!("unexpected assets reload at step {step}"),
        }
        None
    }

    /// Godot listed the properties of ExtraFloor1 during the test.
    pub(super) fn verify_assets_listed(&mut self, stage: u8) -> Option<TestInput> {
        let material = self.asset_property("material_override");
        match stage {
            1 => {
                assert!(material.droppable && material.display() == "Vide", "{material:?}");
                let surface = self.asset_property("material_overlay");
                assert!(surface.embedded && self.resource_shared(&surface), "{surface:?}");
                let mesh = self.asset_property("mesh");
                assert!(mesh.droppable && mesh.display() == "floor.res", "{mesh:?}");
                println!("ASSETS LIST PASS the material slot and the mesh take project files");
                // Like a user, frame the floor first so its materials show in the view.
                self.frame_view();
                self.test.step = 10;
                Some(TestInput::Properties("material-file"))
            }
            2 => {
                assert!(material.display() == "coin_material.tres" && !material.embedded && material.droppable, "{material:?}");
                let text = self.document.text();
                assert!(text.contains("path=\"res://coin/coin_material.tres\""), "the file is an external resource");
                println!("ASSETS FILE PASS coin_material.tres dropped from Fichiers");
                Some(TestInput::Properties("material-clear"))
            }
            3 => {
                assert_eq!(material.display(), "Vide");
                assert!(!self.document.text().contains("coin_material.tres"), "its external resource goes with it");
                println!("ASSETS CLEAR PASS the material slot is empty and its file line is gone");
                Some(TestInput::Properties("material-new"))
            }
            4 => {
                let texture = self.asset_property("material_override›albedo_texture");
                assert!(material.embedded && texture.droppable && texture.display() == "Vide", "{texture:?}");
                Some(TestInput::Properties("texture-file"))
            }
            5 => {
                let texture = self.asset_property("material_override›albedo_texture");
                assert_eq!(texture.display(), "tiles_albedo.webp");
                println!("ASSETS TEXTURE PASS tiles_albedo.webp in the new material");
                Some(TestInput::Properties("material-save"))
            }
            6 => {
                assert!(material.display() == "floor_material.tres" && !material.embedded, "{material:?}");
                let text = self.document.text();
                assert!(text.contains("path=\"res://stage/floor_material.tres\"") && !text.contains("tiles_albedo.webp"), "the texture went into the file");
                assert!(self.files.absolute(std::path::Path::new("stage/floor_material.tres")).is_ok(), "the file is in the project");
                println!("ASSETS SAVE PASS the material is saved as stage/floor_material.tres");
                Some(TestInput::Properties("surface-unique"))
            }
            7 => {
                let surface = self.asset_property("material_overlay");
                assert!(surface.embedded && !self.resource_shared(&surface) && surface.resource_id != "StandardMaterial3D_shared", "{surface:?}");
                println!("ASSETS UNIQUE PASS ExtraFloor1 has its own copy of the shared material");
                // The saved material is a file now: it opens in place, and a value changes the file.
                assert!(material.file == MATERIAL && material.opens(), "{material:?}");
                let texture = self.asset_property("material_override›albedo_texture");
                assert!(texture.droppable && texture.display() == "tiles_albedo.webp", "{texture:?}");
                Some(TestInput::Properties("albedo"))
            }
            8 => {
                let color = self.asset_property("material_override›albedo_color");
                assert_eq!(color.display(), "#FF0000");
                assert!(!self.document.text().contains("Color(1, 0, 0, 1)"), "the scene text stays as it was");
                let file = self.document.file_text(MATERIAL).unwrap();
                assert!(file.contains("albedo_color = Color(1, 0, 0, 1)\nalbedo_texture = ExtResource("), "{file}");
                assert!(self.document.dirty() && self.document.can_undo());
                println!("ASSETS EDIT PASS floor_material.tres opens in the inspector and turns red, the scene stays as it was");
                Some(TestInput::Properties("file-texture"))
            }
            9 => {
                let texture = self.asset_property("material_override›roughness_texture");
                assert_eq!(texture.display(), "tiles_rough.webp");
                assert!(!self.document.text().contains("tiles_rough"), "the scene text stays as it was");
                let file = self.document.file_text(MATERIAL).unwrap();
                assert!(file.contains("path=\"res://stage/tiles_rough.webp\" id=") && file.contains("\nroughness_texture = ExtResource("), "{file}");
                println!("ASSETS FILE TEXTURE PASS tiles_rough.webp dropped inside floor_material.tres");
                Some(TestInput::Properties("file-new"))
            }
            10 => {
                let pass = self.asset_property("material_override›next_pass");
                assert!(pass.embedded && pass.text == "StandardMaterial3D", "{pass:?}");
                assert!(!self.document.text().contains("next_pass"), "the scene text stays as it was");
                let file = self.document.file_text(MATERIAL).unwrap();
                assert!(file.contains("[sub_resource type=\"StandardMaterial3D\" id=") && file.contains("\nnext_pass = SubResource("), "{file}");
                println!("ASSETS FILE NEW PASS a new StandardMaterial3D inside floor_material.tres");
                self.history(false);
                None
            }
            stage => panic!("unexpected assets stage {stage}"),
        }
    }
}
