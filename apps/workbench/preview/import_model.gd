extends RefCounted
## What the advanced window of Godot's importer shows of a 3D model: its nodes,
## meshes, materials and animations, each with its settings. Godot reads both
## only inside its own editor: the names come from the same readers, glTF and
## ufbx, and the options from editor/import/3d (MIT license), in their order.

const E := PROPERTY_HINT_ENUM
const R := PROPERTY_HINT_RANGE
const P := PROPERTY_HINT_FILE
const S := PROPERTY_HINT_SAVE_FILE
const T := PROPERTY_HINT_RESOURCE_TYPE

const LOOPS := "None,Linear,Pingpong"
const OVERRIDE := "Default,Enable,Disable"
const TRACKS := "IfPresent,IfPresentForAll,Never"
const METERS := "0.0,4096.0,0.01,or_greater,suffix:m"
const SKIP := ["import/skip_import", false]
const SCRIPT := ["node/script", null, T, "Script"]
## The name of each option with its default value, then its hint.
const OPTIONS := {
	"node": [["node/node_type", ""], SCRIPT, SKIP],
	"mesh_node": [
		SCRIPT, SKIP,
		["generate/physics", false],
		["generate/navmesh", 0, E, "Disabled,Mesh + NavMesh,NavMesh Only"],
		["physics/body_type", 0, E, "StaticBody3D,RigidBody3D,Area3D"],
		["physics/shape_type", 7, E, "Decompose Convex (Slow),Single Convex (Average),Trimesh (Slow),Box (Fast),Sphere (Fast),Cylinder (Average),Capsule (Fast),Automatic"],
		["physics/physics_material_override", null, T, "PhysicsMaterial"],
		["physics/layer", 1],
		["physics/mask", 1],
		["mesh_instance/layers", 1],
		["mesh_instance/visibility_range_begin", 0.0, R, METERS],
		["mesh_instance/visibility_range_begin_margin", 0.0, R, METERS],
		["mesh_instance/visibility_range_end", 0.0, R, METERS],
		["mesh_instance/visibility_range_end_margin", 0.0, R, METERS],
		["mesh_instance/visibility_range_fade_mode", 0, E, "Disabled,Self,Dependencies"],
		["mesh_instance/cast_shadow", 1, E, "Off,On,Double-Sided,Shadows Only"],
		["decomposition/advanced", false],
		["decomposition/precision", 5, R, "1,10,1"],
		["decomposition/max_concavity", 1.0, R, "0.0,1.0,0.001"],
		["decomposition/symmetry_planes_clipping_bias", 0.05, R, "0.0,1.0,0.001"],
		["decomposition/revolution_axes_clipping_bias", 0.05, R, "0.0,1.0,0.001"],
		["decomposition/min_volume_per_convex_hull", 0.0001],
		["decomposition/resolution", 10000],
		["decomposition/max_num_vertices_per_convex_hull", 32, R, "5,512,1"],
		["decomposition/plane_downsampling", 4, R, "1,16,1"],
		["decomposition/convexhull_downsampling", 4, R, "1,16,1"],
		["decomposition/normalize_mesh", false],
		["decomposition/mode", 0, E, "Voxel,Tetrahedron"],
		["decomposition/convexhull_approximation", true],
		["decomposition/max_convex_hulls", 1, R, "1,100,1"],
		["decomposition/project_hull_vertices", true],
		["primitive/size", Vector3(2, 2, 2)],
		["primitive/height", 1.0],
		["primitive/radius", 1.0],
		["primitive/position", Vector3.ZERO],
		["primitive/rotation", Vector3.ZERO],
		["generate/occluder", 0, E, "Disabled,Mesh + Occluder,Occluder Only"],
		["occluder/simplification_distance", 0.1, R, "0.0,2.0,0.01"],
	],
	"mesh": [
		["save_to_file/enabled", false],
		["save_to_file/path", "", S, "*.res,*.tres,*.mesh"],
		["generate/shadow_meshes", 0, E, OVERRIDE],
		["generate/lightmap_uv", 0, E, OVERRIDE],
		["generate/lods", 0, E, OVERRIDE],
		["lods/normal_merge_angle", 20.0, R, "0,180,1,degrees"],
	],
	"material": [
		["use_external/enabled", false],
		["use_external/path", "", P, "*.res,*.tres,*.material"],
	],
	"animation": [
		["settings/loop_mode", 0, E, LOOPS],
		["save_to_file/enabled", false],
		["save_to_file/path", "", S, "*.res,*.tres,*.anim"],
		["save_to_file/keep_custom_tracks", false],
		["slices/amount", 0, R, "0,256,1"],
	],
	"slice": [
		["name", ""],
		["start_frame", 0],
		["end_frame", 0],
		["loop_mode", 0, E, LOOPS],
		["save_to_file/enabled", false],
		["save_to_file/path", "", S, "*.res,*.anim,*.tres"],
		["save_to_file/keep_custom_tracks", false],
	],
	"animation_node": [
		SCRIPT, SKIP,
		["optimizer/enabled", true],
		["optimizer/max_velocity_error", 0.01, R, "0,1,0.01"],
		["optimizer/max_angular_error", 0.01, R, "0,1,0.01"],
		["optimizer/max_precision_error", 3, R, "1,6,1"],
		["compression/enabled", false],
		["compression/page_size", 8, R, "4,512,1,suffix:kb"],
		["import_tracks/position", 1, E, TRACKS],
		["import_tracks/rotation", 1, E, TRACKS],
		["import_tracks/scale", 1, E, TRACKS],
	],
	"skeleton": [
		SCRIPT, SKIP,
		["rest_pose/load_pose", 0, E, "Default Pose,Use AnimationPlayer,Load External Animation"],
		["rest_pose/external_animation_library", null, T, "Animation,AnimationLibrary"],
		["rest_pose/selected_animation", ""],
		["rest_pose/selected_timestamp", 0.0, R, "0,1,0.001,or_greater,suffix:s"],
		["retarget/bone_map", null, T, "BoneMap"],
		["retarget/bone_renamer/rename_bones", true],
		["retarget/bone_renamer/unique_node/make_unique", true],
		["retarget/bone_renamer/unique_node/skeleton_name", "GeneralSkeleton"],
		["retarget/rest_fixer/apply_node_transforms", true],
		["retarget/rest_fixer/normalize_position_tracks", true],
		["retarget/rest_fixer/reset_all_bone_poses_after_import", true],
		["retarget/rest_fixer/retarget_method", 1, E, "None,Overwrite Axis,Use Retarget Modifier"],
		["retarget/rest_fixer/keep_global_rest_on_leftovers", true],
		["retarget/rest_fixer/copy_bone_skin_scale", true],
		["retarget/rest_fixer/use_global_pose", true],
		["retarget/rest_fixer/original_skeleton_name", "OriginalSkeleton"],
		["retarget/rest_fixer/fix_silhouette/enable", false],
		["retarget/rest_fixer/fix_silhouette/filter", []],
		["retarget/rest_fixer/fix_silhouette/threshold", 15.0],
		["retarget/rest_fixer/fix_silhouette/base_height_adjustment", 0.0, R, "-1,1,0.01"],
		["retarget/remove_tracks/except_bone_transform", false],
		["retarget/remove_tracks/unimportant_positions", true],
		["retarget/remove_tracks/unmapped_bones", 0, E, "None,Remove,Separate Library"],
	],
}
## What changes the names or the list of the elements.
const READ_WITH := ["nodes/use_name_suffixes", "nodes/use_node_type_suffixes", "nodes/import_as_skeleton_bones", "animation/import",
	"animation/fps", "animation/trimming", "animation/import_rest_as_RESET", "gltf/naming_version", "fbx/naming_version", "fbx/allow_geometry_helper_nodes"]

## The options of an element, those of its slices included.
static func options(category: String, stored: Dictionary) -> Array:
	var found: Array = OPTIONS[category].duplicate()
	if category == "animation":
		for slice in clampi(int(stored.get("slices/amount", 0)), 0, 256):
			for option: Array in OPTIONS.slice:
				var named := option.duplicate()
				named[0] = "slice_%d/%s" % [slice + 1, option[0]]
				found.append(named)
	return found

## Whether an option has an effect with the others as they are.
static func useful(category: String, name: String, value: Callable) -> bool:
	if OPTIONS[category].has(SKIP) and name != SKIP[0] and value.call(SKIP[0]):
		return false
	match category:
		"mesh_node":
			var physics: bool = value.call("generate/physics")
			var shape := int(value.call("physics/shape_type"))
			if name.begins_with("physics/"):
				return physics
			if name.begins_with("decomposition/"):
				if not physics or shape != 0:
					return false
				var advanced: bool = value.call("decomposition/advanced")
				return name == "decomposition/advanced" or (name == "decomposition/precision") != advanced
			match name:
				"primitive/position", "primitive/rotation":
					return physics and shape >= 3
				"primitive/size":
					return physics and shape == 3
				"primitive/radius":
					return physics and shape in [4, 5, 6]
				"primitive/height":
					return physics and shape in [5, 6]
				"occluder/simplification_distance":
					return int(value.call("generate/occluder")) != 0
		"mesh", "material", "animation":
			if name.ends_with("/path") or name.ends_with("/keep_custom_tracks"):
				return value.call(name.get_base_dir().path_join("enabled"))
		"animation_node":
			for part: String in ["optimizer", "compression"]:
				if name.begins_with(part + "/") and not name.ends_with("/enabled"):
					return value.call(part + "/enabled")
		"skeleton":
			var pose := int(value.call("rest_pose/load_pose"))
			if name.begins_with("rest_pose/") and name != "rest_pose/load_pose":
				if name == "rest_pose/external_animation_library":
					return pose == 2
				return pose == 1 or (pose == 2 and not (name == "rest_pose/selected_animation" and value.call("rest_pose/external_animation_library") is Animation))
			if name.begins_with("retarget/") and name != "retarget/bone_map":
				if value.call("retarget/bone_map") == null:
					return false
				if name.begins_with("retarget/rest_fixer/fix_silhouette/"):
					return name.ends_with("/enable") or value.call("retarget/rest_fixer/fix_silhouette/enable")
				var method := int(value.call("retarget/rest_fixer/retarget_method"))
				match name.get_file():
					"keep_global_rest_on_leftovers":
						return method == 1
					"original_skeleton_name", "copy_bone_skin_scale", "use_global_pose":
						return method == 2
	return true

var _key := ""
var _elements := []

## The elements of a model, in the order of its tree: what names each one in the
## file, and its place in the list. `setting` gives an option of the whole model.
func elements(path: String, importer: String, setting: Callable) -> Array:
	var file := "res://" + path
	var key := "%s|%d|%s|%s" % [path, FileAccess.get_modified_time(file), importer, READ_WITH.map(setting)]
	if key != _key:
		_key = key
		_elements = []
		var root := _read(file, setting)
		if root:
			if setting.call("animation/import_rest_as_RESET"):
				_rest_animation(root)
			if setting.call("nodes/use_name_suffixes"):
				_rename(root, root, bool(setting.call("nodes/use_node_type_suffixes")))
			for child in root.get_children():
				_add_node(child, root, 0, importer == "scene", {})
			_add_parts(root, 0, importer == "scene", {})
			root.free()
	return _elements

## The model as its reader gives it, or null.
func _read(file: String, setting: Callable) -> Node:
	var extension := file.get_extension().to_lower()
	if extension in ["glb", "gltf", "fbx"]:
		var document: GLTFDocument = FBXDocument.new() if extension == "fbx" else GLTFDocument.new()
		var state: GLTFState = FBXState.new() if extension == "fbx" else GLTFState.new()
		# The names are enough: no picture is read, nor written next to the model.
		state.handle_binary_image_mode = GLTFState.HANDLE_BINARY_IMAGE_MODE_DISCARD_TEXTURES
		state.import_as_skeleton_bones = bool(setting.call("nodes/import_as_skeleton_bones"))
		state.bake_fps = float(setting.call("animation/fps"))
		var naming: Variant = setting.call("fbx/naming_version" if extension == "fbx" else "gltf/naming_version")
		if naming != null and "naming_version" in document:
			document.set("naming_version", int(naming))
		if extension == "fbx":
			state.set("allow_geometry_helper_nodes", bool(setting.call("fbx/allow_geometry_helper_nodes")))
		if document.append_from_file(ProjectSettings.globalize_path(file), state, 0, file.get_base_dir()) != OK:
			return null
		state.create_animations = bool(setting.call("animation/import"))
		return document.generate_scene(state, state.bake_fps, bool(setting.call("animation/trimming")), false)
	# Only Godot's editor reads the other formats: their last import tells the names.
	var scene := load(file) as PackedScene if ResourceLoader.exists(file) else null
	return scene.instantiate() if scene else null

func _add_node(node: Node, root: Node, depth: int, whole: bool, unnamed: Dictionary) -> void:
	var category := "node"
	if node is MeshInstance3D or node is ImporterMeshInstance3D:
		category = "mesh_node"
	elif node is AnimationPlayer:
		category = "animation_node"
	elif node is Skeleton3D:
		category = "skeleton"
	_elements.append({"key": "nodes/" + str(node.get_meta("import_id", "PATH:" + str(root.get_path_to(node)))), "name": str(node.name), "category": category,
		"icon": "MeshInstance3D" if category == "mesh_node" else node.get_class(), "depth": depth,
		# A library keeps nothing of the nodes themselves.
		"editable": whole or category in ["animation_node", "skeleton"]})
	_add_parts(node, depth + 1, whole, unnamed)
	for child in node.get_children():
		_add_node(child, root, depth + 1, whole, unnamed)

## The animations of a player, or the mesh of a node with its materials.
func _add_parts(node: Node, depth: int, whole: bool, unnamed: Dictionary) -> void:
	if node is AnimationPlayer:
		for name: StringName in node.get_animation_list():
			_elements.append({"key": "animations/" + name, "name": str(name), "category": "animation", "icon": "Animation", "depth": depth,
				"editable": true, "loop": int((node as AnimationPlayer).get_animation(name).loop_mode)})
	var mesh: Resource = node.get("mesh") if whole else null
	if mesh == null:
		return
	_add_resource("meshes/", mesh, "mesh", "Mesh", depth, unnamed)
	for surface: int in mesh.get_surface_count():
		var material: Material = mesh.get_surface_material(surface) if mesh is ImporterMesh else (mesh as Mesh).surface_get_material(surface)
		if material:
			_add_resource("materials/", material, "material", "StandardMaterial3D", depth + 1, unnamed)

## Godot keeps settings by name: without one, it would never find them again.
func _add_resource(kind: String, resource: Resource, category: String, icon: String, depth: int, unnamed: Dictionary) -> void:
	var id := str(resource.get_meta("import_id", resource.resource_name))
	var named := not id.is_empty()
	if not named:
		id = unnamed.get_or_add(resource, "@%d" % unnamed.size())
	_elements.append({"key": kind + id, "name": resource.resource_name if named else "Sans nom", "category": category, "icon": icon, "depth": depth, "editable": named})

func _rest_animation(root: Node) -> void:
	var players := root.find_children("*", "AnimationPlayer", true, false)
	var player: AnimationPlayer = players[0] if not players.is_empty() else AnimationPlayer.new()
	if players.is_empty():
		player.name = "AnimationPlayer"
		root.add_child(player)
	if players.any(func(other: AnimationPlayer) -> bool: return other.has_animation(&"RESET")):
		return
	if not player.has_animation_library(&""):
		player.add_animation_library(&"", AnimationLibrary.new())
	player.get_animation_library(&"").add_animation(&"RESET", Animation.new())

## The end that numbers a name, which Blender adds to a copy: rock-col_001.
static func _tail(name: String) -> int:
	var end := name.length()
	while end > 0 and (name[end - 1] == "_" or name[end - 1] <= " " or name[end - 1].is_valid_int()):
		end -= 1
	return end

static func _marked(name: String, mark: String) -> bool:
	var what := name.left(_tail(name)).to_lower()
	return what.contains("$" + mark) or what.ends_with("-" + mark) or what.ends_with("_" + mark)

static func _unmarked(name: String, mark: String) -> String:
	var end := _tail(name)
	var what := name.left(end)
	if what.containsn("$" + mark):
		return what.replace("$" + mark, "") + name.substr(end)
	return what.left(what.length() - mark.length() - 1) + name.substr(end)

## The names after the ends that Godot reads, as in "rock-col" or "walk-loop".
func _rename(node: Node, root: Node, typed: bool) -> void:
	for child in node.get_children():
		_rename(child, root, typed)
	var name := str(node.name)
	if node != root and _marked(name, "noimp"):
		node.get_parent().remove_child(node)
		node.free()
		return
	var mesh: Resource = node.get("mesh")
	if mesh:
		for surface: int in mesh.get_surface_count():
			var material: Material = mesh.get_surface_material(surface) if mesh is ImporterMesh else (mesh as Mesh).surface_get_material(surface)
			for mark: String in ["alpha", "vcol"]:
				if material is BaseMaterial3D and _marked(material.resource_name, mark):
					material.resource_name = _unmarked(material.resource_name, mark)
	if node is AnimationPlayer:
		for library: StringName in node.get_animation_library_list():
			var animations: AnimationLibrary = node.get_animation_library(library)
			for animation: StringName in animations.get_animation_list():
				var fixed := str(animation)
				for mark: String in ["loop_mode", "loop", "cycle"]:
					if _marked(fixed, mark):
						animations.get_animation(StringName(fixed)).loop_mode = Animation.LOOP_LINEAR
						var next := _unmarked(fixed, mark)
						animations.rename_animation(StringName(fixed), StringName(next))
						fixed = next
	if not typed or node == root:
		return
	for mark: String in ["occ", "occonly", "navmesh", "colonly", "convcolonly", "rigid", "col", "convcol", "vehicle", "wheel"]:
		if _marked(name, mark):
			_retype(node, mark, _unmarked(name, mark), mesh)
			return
	if mesh:
		for mark: String in ["col", "convcol", "occ"]:
			if _marked(mesh.resource_name, mark):
				mesh.resource_name = _unmarked(mesh.resource_name, mark)
				if mark != "occ":
					_add_body(node)
				return

func _retype(node: Node, mark: String, fixed: String, mesh: Resource) -> void:
	match mark:
		"occ", "col", "convcol":
			if mesh:
				if not fixed.is_empty() and not node.get_parent().has_node(NodePath(fixed)):
					node.name = fixed
				if mark != "occ":
					_add_body(node)
		"occonly":
			if mesh:
				node.get_parent().remove_child(node)
				node.free()
		"navmesh":
			if mesh:
				_replace(node, NavigationRegion3D.new(), fixed)
		"colonly", "convcolonly":
			if fixed.is_empty():
				node.get_parent().remove_child(node)
				node.free()
			elif mesh or node.has_meta("empty_draw_type"):
				_replace(node, StaticBody3D.new(), fixed)
		"rigid":
			if mesh:
				_wrap(node, RigidBody3D.new(), fixed)
		"vehicle":
			_wrap(node, VehicleBody3D.new(), fixed)
		"wheel":
			_wrap(node, VehicleWheel3D.new(), fixed)

func _add_body(node: Node) -> void:
	var body := StaticBody3D.new()
	body.name = "StaticBody3D"
	node.add_child(body, true)

func _replace(node: Node, other: Node, name: String) -> void:
	node.replace_by(other)
	node.free()
	other.name = name

## The node goes inside the other, with its children left to the other as Godot does.
func _wrap(node: Node, other: Node, name: String) -> void:
	node.replace_by(other)
	other.name = name
	node.name = name
	other.add_child(node, true)
