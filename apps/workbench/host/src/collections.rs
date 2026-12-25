//! The properties test on node paths and collections: a path typed in, a node
//! of the tree dropped on a path, an array that grows and an element edited
//! in a typed array and in a packed one, a dictionary, an array of nodes, a
//! nested array and a dictionary with Vector2i keys.

use crate::{TestInput, Workbench, properties::NodeProperty};

impl Workbench {
    fn collection_property(&self, name: &str) -> NodeProperty {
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

    /// Each scene reload of the test: thirteen edits, thirteen undos, thirteen redos, then the save.
    pub(super) fn verify_collections_reload(&mut self) -> Option<TestInput> {
        let step = self.test.step;
        self.test.step += 1;
        match step {
            // Godot lists the properties again after each edit.
            10 | 11 => self.test.props_next = Some(step as u8 - 8),
            12 | 13 => self.test.props_next = Some(step as u8 - 7),
            14..=16 => self.test.props_next = Some(step as u8 - 6),
            17 | 18 => self.test.props_next = Some(step as u8 - 5),
            19 | 20 => self.test.props_next = Some(step as u8 - 4),
            21 => self.test.props_next = Some(19),
            22 => self.test.props_next = Some(21),
            23..=34 => self.history(false),
            35 => {
                assert!(!self.document.dirty(), "undoing every edit must restore the file");
                println!("COLLECTIONS UNDO PASS the scene text is back to the saved file");
                self.history(true);
            }
            36..=47 => self.history(true),
            48 => {
                self.save();
                assert!(!self.document.dirty(), "{}", self.status);
                println!("COLLECTIONS PASS");
            }
            step => panic!("unexpected collections reload at step {step}"),
        }
        None
    }

    /// Godot listed the properties of ExtraFloor1 during the test.
    pub(super) fn verify_collections_listed(&mut self, stage: u8) -> Option<TestInput> {
        let property = |name: &str| self.collection_property(name);
        match stage {
            1 => {
                let target = property("target");
                assert!(target.kind == "nodepath" && target.editable && target.display().is_empty(), "{target:?}");
                let skeleton = property("skeleton");
                assert!(skeleton.kind == "nodepath" && skeleton.editable && skeleton.display() == "../GridMap", "{skeleton:?}");
                let waypoints = property("waypoints");
                assert!(waypoints.kind == "array" && waypoints.text == "Array[Vector3] (0)", "{waypoints:?}");
                let tags = property("tags");
                assert!(tags.kind == "array" && tags.text == "PackedStringArray (1)", "{tags:?}");
                println!("COLLECTIONS LIST PASS two node paths, a typed array and a packed array");
                self.test.step = 10;
                Some(TestInput::Properties("target-type"))
            }
            2 => {
                assert_eq!(property("target").display(), "../Reflection1");
                println!("COLLECTIONS PATH PASS target typed as ../Reflection1");
                Some(TestInput::Properties("skeleton-drop"))
            }
            3 => {
                assert_eq!(property("skeleton").display(), "../Reflection2");
                println!("COLLECTIONS DROP PASS Reflection2 dropped from the tree, Godot made the path relative");
                // Opening an array lists it again, without an edit.
                self.test.props_next = Some(4);
                Some(TestInput::Properties("waypoints-open"))
            }
            4 => {
                let waypoints = property("waypoints");
                assert!(self.properties.expanded.contains("waypoints"), "the array opens");
                assert_eq!(waypoints.children.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["waypoints›#size"]);
                Some(TestInput::Properties("waypoints-size"))
            }
            5 => {
                let waypoints = property("waypoints");
                assert_eq!(waypoints.text, "Array[Vector3] (2)");
                assert_eq!(property("waypoints›1").components(), [0., 0., 0.]);
                println!("COLLECTIONS SIZE PASS waypoints grew to two elements");
                Some(TestInput::Properties("waypoint-y"))
            }
            6 => {
                assert_eq!(property("waypoints›1").components(), [0., 3., 0.]);
                println!("COLLECTIONS ELEMENT PASS waypoints[1] is (0, 3, 0)");
                self.test.props_next = Some(7);
                Some(TestInput::Properties("tags-open"))
            }
            7 => {
                let tag = property("tags›0");
                assert!(tag.kind == "string" && tag.editable && tag.display() == "sol", "{tag:?}");
                Some(TestInput::Properties("tag"))
            }
            8 => {
                assert_eq!(property("tags›0").display(), "pont");
                println!("COLLECTIONS PACKED PASS tags[0] is pont");
                let first = property("waypoints›0");
                assert!(first.removable && !first.movable && property("waypoints›1").movable, "{first:?}");
                Some(TestInput::Properties("waypoint-remove"))
            }
            9 => {
                assert_eq!(property("waypoints").text, "Array[Vector3] (1)");
                assert_eq!(property("waypoints›0").components(), [0., 3., 0.]);
                println!("COLLECTIONS REMOVE PASS the first waypoint is gone");
                let target = property("cible");
                assert!(target.kind == "nodepath" && target.editable && target.display().is_empty(), "{target:?}");
                Some(TestInput::Properties("cible-drop"))
            }
            10 => {
                assert_eq!(property("cible").display(), "../GridMap");
                let header = self.document.text().lines().find(|line| line.starts_with("[node name=\"ExtraFloor1\"")).unwrap_or_default().to_owned();
                assert!(header.ends_with(" node_paths=PackedStringArray(\"cible\")]"), "{header}");
                println!("COLLECTIONS NODE PASS GridMap dropped on a Node3D variable, listed in node_paths");
                self.test.props_next = Some(11);
                Some(TestInput::Properties("stats-open"))
            }
            11 => {
                let stats = property("stats");
                assert!(stats.kind == "dictionary" && stats.text == "Dictionary[String, int] (0)", "{stats:?}");
                assert_eq!(stats.children.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["stats›#new"]);
                Some(TestInput::Properties("stats-key"))
            }
            12 => {
                let entry = property("stats›@0");
                assert!(entry.label == "vie" && entry.kind == "int" && entry.value == serde_json::json!(0) && entry.removable, "{entry:?}");
                println!("COLLECTIONS KEY PASS the key vie was added with 0");
                Some(TestInput::Properties("stats-value"))
            }
            13 => {
                assert_eq!(property("stats›@0").value, serde_json::json!(3));
                println!("COLLECTIONS DICTIONARY PASS stats.vie is 3");
                self.test.props_next = Some(14);
                Some(TestInput::Properties("gardes-open"))
            }
            14 => {
                let gardes = property("gardes");
                assert!(gardes.kind == "array" && gardes.text == "Array[Node3D] (0)", "{gardes:?}");
                Some(TestInput::Properties("gardes-size"))
            }
            15 => {
                let slot = property("gardes›1");
                assert!(slot.kind == "nodepath" && slot.editable && slot.display().is_empty(), "{slot:?}");
                Some(TestInput::Properties("gardes-drop"))
            }
            16 => {
                assert_eq!(property("gardes›1").display(), "../GridMap");
                assert!(property("gardes›0").display().is_empty());
                let header = self.document.text().lines().find(|line| line.starts_with("[node name=\"ExtraFloor1\"")).unwrap_or_default().to_owned();
                assert!(header.ends_with(" node_paths=PackedStringArray(\"cible\", \"gardes\")]"), "{header}");
                println!("COLLECTIONS NODE ARRAY PASS GridMap dropped on gardes[1], the empty slot stays null, gardes listed in node_paths");
                self.test.props_next = Some(17);
                Some(TestInput::Properties("grille-open"))
            }
            17 => {
                let row = property("grille›0");
                assert!(row.kind == "array" && row.text == "Array (2)" && row.removable, "{row:?}");
                self.test.props_next = Some(18);
                Some(TestInput::Properties("grille-inner-open"))
            }
            18 => {
                let cell = property("grille›0›1");
                assert!(cell.kind == "int" && cell.editable && cell.value == serde_json::json!(2), "{cell:?}");
                Some(TestInput::Properties("grille-value"))
            }
            19 => {
                assert_eq!(property("grille›0›1").value, serde_json::json!(5));
                println!("COLLECTIONS NESTED PASS grille[0][1] is 5 in an array inside an array");
                self.test.props_next = Some(20);
                Some(TestInput::Properties("points-open"))
            }
            20 => {
                let new = property("points›#new");
                assert!(new.label == "Nouvelle clé (Vector2i)" && new.kind == "string" && new.editable, "{new:?}");
                Some(TestInput::Properties("points-key"))
            }
            21 => {
                let entry = property("points›@0");
                assert!(entry.label == "Vector2i(1, 2)" && entry.kind == "string" && entry.removable, "{entry:?}");
                println!("COLLECTIONS KEY TYPE PASS the key Vector2i(1, 2) was typed as Godot writes it");
                self.history(false);
                None
            }
            stage => panic!("unexpected collections stage {stage}"),
        }
    }
}
