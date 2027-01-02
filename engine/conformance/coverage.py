"""Measure how much of Godot the engine covers and write coverage.json for the docs.

Every total comes from the pinned Godot: its GDScript tests, the API its binary
dumps, and its output for each script of LANGUAGE. --check fails when
coverage.json no longer matches the measurement.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

import gdscript
from compare import BUILD, CASES, ENGINE, HERE, TARGET
from language import LANGUAGE

ROOT = HERE.parents[1]
OUTPUT = HERE / "coverage.json"
SUITES = ["parser/features", "analyzer/features", "runtime/features", "runtime/errors"]

# The first base class that matches gives a class its area.
AREAS = [
    ("User interface", ["Control", "Window", "CanvasLayer", "Theme", "StyleBox", "Font", "TextServer",
                        "ButtonGroup", "SyntaxHighlighter", "TreeItem", "TextLine", "TextParagraph"]),
    ("Physics", ["CollisionObject2D", "CollisionObject3D", "Joint2D", "Joint3D", "Shape2D", "Shape3D",
                 "CollisionShape2D", "CollisionShape3D", "CollisionPolygon2D", "CollisionPolygon3D",
                 "RayCast2D", "RayCast3D", "ShapeCast2D", "ShapeCast3D", "SoftBody3D", "SpringArm3D",
                 "PhysicsMaterial", "PhysicsServer2D", "PhysicsServer3D", "PhysicsDirectBodyState2D",
                 "PhysicsDirectBodyState3D", "PhysicsDirectSpaceState2D", "PhysicsDirectSpaceState3D",
                 "KinematicCollision2D", "KinematicCollision3D"]),
    ("Animation", ["AnimationMixer", "Animation", "AnimationLibrary", "AnimationNode", "Tween", "Tweener",
                   "AnimationNodeStateMachinePlayback", "SpriteFrames", "SkeletonModifier3D"]),
    ("Audio", ["AudioStream", "AudioStreamPlayback", "AudioStreamPlayer", "AudioStreamPlayer2D",
               "AudioStreamPlayer3D", "AudioListener2D", "AudioListener3D", "AudioServer", "AudioEffect",
               "AudioEffectInstance", "AudioBusLayout", "AudioSample", "AudioSamplePlayback"]),
    ("Navigation", ["AStar2D", "AStar3D", "AStarGrid2D", "NavigationServer2D", "NavigationServer3D",
                    "NavigationAgent2D", "NavigationAgent3D", "NavigationRegion2D", "NavigationRegion3D",
                    "NavigationLink2D", "NavigationLink3D", "NavigationObstacle2D", "NavigationObstacle3D",
                    "NavigationMesh", "NavigationPolygon"]),
    ("Networking", ["PacketPeer", "StreamPeer", "TCPServer", "SocketServer", "UDPServer", "HTTPClient",
                    "HTTPRequest", "MultiplayerAPI", "MultiplayerSpawner", "MultiplayerSynchronizer",
                    "ENetConnection", "IP", "TLSOptions", "DTLSServer", "WebRTCPeerConnection", "UPNP"]),
    ("Input", ["InputEvent", "Input", "InputMap", "Shortcut"]),
    ("Rendering and shaders", ["RenderingServer", "RenderingDevice", "Shader", "Material", "Texture", "Mesh",
                               "Environment", "Sky", "Image", "Viewport", "VisualShaderNode", "World3D",
                               "World2D", "CameraAttributes", "Compositor", "CompositorEffect",
                               "RenderData", "RenderSceneBuffers", "RenderSceneData"]),
    ("3D nodes", ["Node3D"]),
    ("2D nodes", ["CanvasItem"]),
    ("Nodes and scene tree", ["Node", "MainLoop", "PackedScene", "SceneState", "SceneTreeTimer"]),
    ("Files and system", ["FileAccess", "DirAccess", "OS", "Time", "DisplayServer", "ConfigFile", "JSON",
                          "XMLParser", "ZIPReader", "ZIPPacker", "PCKPacker", "ProjectSettings", "Engine"]),
    ("Objects and resources", ["Resource", "ClassDB", "ResourceLoader", "ResourceSaver", "Script"]),
]
CORE = {"Object", "RefCounted"}
OTHER = "Other services"

# What the passing cases observe in both engines: the class, its members and
# the scripts that use them. Members whose effect no case compares, such as
# drawing and sound, are left out.
VERIFIED = [
    ("Object", ["get_class", "is_class"], "core/values.gd"),
    ("Object", ["call_deferred", "is_queued_for_deletion"], "mutations/carrier.gd"),
    ("Object", ["connect", "notification"], "changes/world.gd"),
    ("Object", ["get_meta"], "scenes/world.gd"),
    ("Object", ["get_property_list", "get_method_list", "get_signal_list", "set_meta"],
     "gdscript/members.gd"),
    ("Script", ["get_script_property_list", "get_script_method_list", "get_script_signal_list",
                "get_script_constant_map"], "gdscript/members.gd"),
    ("Node", ["name", "get_node", "get_child", "move_child", "reparent", "queue_free",
              "_enter_tree", "_ready", "_exit_tree"], "mutations/carrier.gd"),
    ("Node", ["add_child", "add_sibling", "remove_child", "get_children", "get_child_count", "get_parent",
              "get_index", "get_path", "get_path_to", "has_node", "find_child", "find_children",
              "is_ancestor_of", "is_inside_tree", "is_node_ready", "request_ready", "owner",
              "propagate_notification", "ready", "renamed", "tree_entered", "tree_exiting", "tree_exited",
              "child_entered_tree", "child_exiting_tree", "child_order_changed"], "changes/world.gd"),
    ("Node", ["is_in_group", "scene_file_path"], "scenes/unit.gd"),
    ("Node", ["get_node_or_null", "get_tree", "process_mode", "process_priority", "can_process",
              "set_process", "is_processing", "is_physics_processing"], "frames/world.gd"),
    ("Node", ["_process", "_physics_process"], "frames/ticker.gd"),
    ("CanvasItem", ["visible", "show", "hide", "is_visible_in_tree", "queue_redraw", "draw", "hidden",
                    "visibility_changed"], "changes/world.gd"),
    ("CanvasItem", ["_draw"], "changes/leaf.gd"),
    ("Node2D", ["position", "global_position"], "mutations/carrier.gd"),
    ("Node2D", ["rotation", "rotation_degrees", "scale", "skew", "transform", "global_rotation",
                "global_rotation_degrees", "global_scale", "global_skew", "global_transform", "rotate",
                "translate", "apply_scale", "global_translate", "to_global", "to_local"],
     "transforms/world.gd"),
    ("Node3D", ["position", "global_position"], "spatial/route.gd"),
    ("Node3D", ["rotation", "rotation_degrees", "scale", "basis", "transform", "global_rotation",
                "global_rotation_degrees", "global_basis", "global_transform", "to_global", "to_local"],
     "transforms/world.gd"),
    ("SceneTree", ["process_frame", "physics_frame", "paused", "create_timer", "quit"], "frames/world.gd"),
    ("SceneTree", ["node_added", "node_removed", "node_renamed"], "changes/world.gd"),
    ("SceneTree", ["root", "get_nodes_in_group", "get_first_node_in_group", "get_node_count_in_group",
                   "call_group", "set_group"], "scenes/world.gd"),
    ("SceneTree", ["current_scene"], "scenes/registry.gd"),
    ("SceneTree", ["change_scene_to_file", "reload_current_scene"], "changing/a.gd"),
    ("SceneTree", ["change_scene_to_packed", "scene_changed"], "changing/b.gd"),
    ("SceneTreeTimer", ["time_left", "timeout"], "frames/world.gd"),
    ("PackedScene", ["instantiate"], "scenes/world.gd"),
    ("Resource", ["resource_name"], "core/badge.tres"),
    ("Resource", ["resource_path"], "scenes/world.gd"),
    ("ResourceLoader", ["exists"], "scenes/world.gd"),
    ("PackedScene", ["pack", "can_instantiate"], "saving/world.gd"),
    ("Resource", ["take_over_path", "generate_scene_unique_id", "resource_scene_unique_id", "is_built_in"],
     "saving/world.gd"),
    ("Resource", ["copy_from_resource"], "saving/more.gd"),
    ("ResourceSaver", ["save", "get_recognized_extensions"], "saving/world.gd"),
    ("ResourceLoader", ["load"], "saving/more.gd"),
    ("Object", ["get_meta_list"], "saving/world.gd"),
    ("Node", ["unique_name_in_owner", "set_editable_instance", "is_editable_instance"], "saving/world.gd"),
    ("PackedDataContainer", ["pack", "size"], "gdscript/container.gd"),
    ("PackedDataContainerRef", ["size"], "gdscript/container.gd"),
    ("Engine", ["has_singleton"], "gdscript/classdb.gd"),
    ("FileDialog", ["get_favorite_list", "get_recent_list", "set_favorite_list", "set_recent_list"],
     "gdscript/errors/assign.gd"),
    ("Engine", ["get_physics_frames", "get_process_frames", "is_in_physics_frame"], "frames/world.gd"),
    ("ClassDB", ["class_exists", "is_parent_class"], "core/values.gd"),
    ("ClassDB", ["can_instantiate", "class_call_static", "class_get_api_type", "class_get_enum_constants",
                 "class_get_enum_list", "class_get_integer_constant", "class_get_integer_constant_enum",
                 "class_get_integer_constant_list", "class_get_method_argument_count", "class_get_method_list",
                 "class_get_property", "class_get_property_default_value", "class_get_property_getter",
                 "class_get_property_list", "class_get_property_setter", "class_get_signal",
                 "class_get_signal_list", "class_has_enum", "class_has_integer_constant", "class_has_method",
                 "class_has_signal", "class_set_property", "get_class_list", "get_inheriters_from_class",
                 "get_parent_class", "instantiate", "is_class_enabled", "is_class_enum_bitfield",
                 "is_class_exposed"], "gdscript/classdb.gd"),
    ("Engine", ["get_singleton", "register_singleton", "unregister_singleton", "get_frames_drawn",
                "get_frames_per_second", "get_physics_interpolation_fraction", "get_version_info", "is_editor_hint",
                "max_fps", "max_physics_steps_per_frame", "physics_jitter_fix", "physics_ticks_per_second",
                "print_error_messages", "print_to_stdout", "time_scale"], "settings/world.gd"),
    ("ProjectSettings", ["add_property_info", "check_changed_settings_in_group", "clear", "get_changed_settings",
                         "get_order", "get_setting", "get_setting_with_override",
                         "get_setting_with_override_and_custom_features", "globalize_path", "has_setting",
                         "localize_path", "set_as_basic", "set_as_internal", "set_initial_value", "set_order",
                         "set_restart_if_changed", "set_setting", "settings_changed"], "settings/world.gd"),
    ("OS", ["get_user_data_dir"], "settings/world.gd"),
    ("OS", ["get_cmdline_user_args"], "node2d/motion.gd"),
    ("OS", ["has_feature"], "gdscript/values.gd"),
    ("FileAccess", ["open", "store_string"], "relay/relay.gd"),
    ("Shader", ["get_mode"], "spatial/route.gd"),
    ("AStar3D", ["add_point", "connect_points", "get_id_path"], "spatial/route.gd"),
    ("PacketPeer", ["get_packet", "put_packet"], "loopback/packet.gd"),
    ("PacketPeerUDP", ["bind", "close", "get_local_port", "is_bound", "set_dest_address", "wait"],
     "loopback/packet.gd"),
    ("InputEvent", ["device", "accumulate", "as_text", "get_action_strength", "is_action",
                    "is_action_pressed", "is_action_type", "is_canceled", "is_echo", "is_match", "is_pressed", "is_released", "xformed_by"],
     "input/events.gd"),
    ("InputEventFromWindow", ["window_id"], "input/events.gd"),
    ("InputEventWithModifiers", ["alt_pressed", "command_or_control_autoremap", "ctrl_pressed", "meta_pressed",
                                 "shift_pressed", "get_modifiers_mask", "is_command_or_control_pressed"],
     "input/events.gd"),
    ("InputEventKey", ["echo", "key_label", "keycode", "location", "physical_keycode", "pressed", "unicode",
                       "as_text_key_label", "as_text_keycode", "as_text_location", "as_text_physical_keycode",
                       "get_key_label_with_modifiers", "get_keycode_with_modifiers"], "input/events.gd"),
    ("InputEventMouse", ["button_mask", "global_position", "position"], "input/events.gd"),
    ("InputEventMouseButton", ["button_index", "canceled", "double_click", "factor", "pressed"],
     "input/events.gd"),
    ("InputEventMouseMotion", ["pressure", "relative", "screen_relative", "velocity"], "input/events.gd"),
    ("InputEventJoypadMotion", ["axis", "axis_value"], "input/events.gd"),
    ("InputEventJoypadButton", ["button_index", "pressed", "pressure"], "input/events.gd"),
    ("InputEventScreenTouch", ["canceled", "index", "position", "pressed"], "input/events.gd"),
    ("InputEventScreenDrag", ["index", "pressure", "relative"], "input/events.gd"),
    ("InputEventAction", ["action", "pressed", "strength"], "input/events.gd"),
    ("InputEventPanGesture", ["delta"], "input/events.gd"),
    ("InputEventMagnifyGesture", ["factor"], "input/events.gd"),
    ("InputEventMIDI", ["channel", "message", "pitch", "velocity"], "input/events.gd"),
    ("InputEventShortcut", ["shortcut"], "input/events.gd"),
    ("Shortcut", ["events", "get_as_text", "has_valid_event", "matches_event"], "input/events.gd"),
    ("InputMap", ["action_add_event", "action_erase_event", "action_erase_events", "action_get_deadzone",
                  "action_get_events", "action_has_event", "action_set_deadzone", "add_action", "erase_action",
                  "event_is_action", "get_action_description", "get_actions", "has_action",
                  "load_from_project_settings", "project_settings_loaded"], "input/actions.gd"),
    ("Input", ["emulate_mouse_from_touch", "emulate_touch_from_mouse", "mouse_mode", "use_accumulated_input",
               "action_press", "action_release", "flush_buffered_events", "get_action_raw_strength",
               "get_action_strength", "get_axis", "get_current_cursor_shape", "get_joy_axis",
               "get_mouse_button_mask", "get_vector", "is_action_just_pressed",
               "is_action_just_pressed_by_event", "is_action_just_released",
               "is_action_just_released_by_event", "is_action_pressed", "is_anything_pressed",
               "is_joy_button_pressed", "is_key_pressed", "is_mouse_button_pressed",
               "is_physical_key_pressed", "parse_input_event"], "input/world.gd"),
    ("Node", ["get_viewport", "get_window", "set_process_input", "is_processing_input",
              "is_processing_shortcut_input", "is_processing_unhandled_input",
              "is_processing_unhandled_key_input", "set_process_unhandled_input",
              "set_process_unhandled_key_input"], "input/world.gd"),
    ("Node", ["_input", "_shortcut_input", "_unhandled_input", "_unhandled_key_input"], "input/listener.gd"),
    ("CanvasItem", ["get_global_mouse_position", "get_local_mouse_position", "get_viewport_rect",
                    "make_input_local"], "input/world.gd"),
    ("Viewport", ["get_final_transform", "get_mouse_position", "get_screen_transform", "get_stretch_transform",
                  "get_visible_rect", "gui_disable_input", "push_input"], "input/world.gd"),
    ("Viewport", ["is_input_handled", "set_input_as_handled"], "input/listener.gd"),
    ("Window", ["size", "window_input"], "input/world.gd"),
    ("OS", ["find_keycode_from_string", "get_keycode_string", "is_keycode_unicode"], "input/events.gd"),
    ("Resource", ["changed"], "input/events.gd"),
    ("Object", ["property_list_changed"], "input/events.gd"),
    ("Resource", ["duplicate", "duplicate_deep"], "saving/copies.gd"),
    ("DirAccess", ["change_dir", "copy", "copy_absolute", "create_link", "create_temp", "current_is_dir",
                  "dir_exists", "dir_exists_absolute", "file_exists", "get_current_dir", "get_current_drive",
                  "get_directories", "get_directories_at", "get_drive_count", "get_drive_label", "get_drive_name",
                  "get_files", "get_files_at", "get_filesystem_type", "get_next", "get_open_error",
                  "get_space_left", "include_hidden", "include_navigational", "is_bundle", "is_case_sensitive",
                  "is_equivalent", "is_link", "list_dir_begin", "list_dir_end", "make_dir", "make_dir_absolute",
                  "make_dir_recursive", "make_dir_recursive_absolute", "open", "read_link", "remove",
                  "remove_absolute", "rename", "rename_absolute"],
     "files/files.gd"),
    ("FileAccess", ["big_endian", "close", "create_temp", "eof_reached", "file_exists", "flush", "get_16", "get_32",
                  "get_64", "get_8", "get_access_time", "get_as_text", "get_buffer", "get_csv_line", "get_double",
                  "get_error", "get_extended_attribute", "get_extended_attribute_string",
                  "get_extended_attributes_list", "get_file_as_bytes", "get_file_as_string", "get_float",
                  "get_half", "get_hidden_attribute", "get_length", "get_line", "get_md5", "get_modified_time",
                  "get_open_error", "get_pascal_string", "get_path", "get_path_absolute", "get_position",
                  "get_read_only_attribute", "get_real", "get_sha256", "get_size", "get_unix_permissions",
                  "get_var", "is_open", "open", "open_compressed", "open_encrypted", "open_encrypted_with_pass",
                  "remove_extended_attribute", "resize", "seek", "seek_end", "set_extended_attribute",
                  "set_extended_attribute_string", "set_hidden_attribute", "set_read_only_attribute",
                  "set_unix_permissions", "store_16", "store_32", "store_64", "store_8", "store_buffer",
                  "store_csv_line", "store_double", "store_float", "store_half", "store_line",
                  "store_pascal_string", "store_real", "store_string", "store_var"],
     "files/files.gd"),
    ("OS", ["get_name"], "files/files.gd"),
    ("ConfigFile", ["clear", "encode_to_text", "erase_section", "erase_section_key", "get_section_keys",
                    "get_sections", "get_value", "has_section", "has_section_key", "load", "load_encrypted",
                    "load_encrypted_pass", "parse", "save", "save_encrypted", "save_encrypted_pass", "set_value"],
     "data/config.gd"),
    ("JSON", ["data", "get_error_line", "get_error_message", "get_parsed_text", "parse", "parse_string", "stringify"],
     "data/json.gd"),
    ("JSON", ["from_native", "to_native"], "data/native.gd"),
    ("Marshalls", ["base64_to_raw", "base64_to_utf8", "base64_to_variant", "raw_to_base64", "utf8_to_base64",
                   "variant_to_base64"], "data/crypto.gd"),
    ("HashingContext", ["finish", "start", "update"], "data/crypto.gd"),
    ("HMACContext", ["finish", "start", "update"], "data/crypto.gd"),
    ("AESContext", ["finish", "get_iv_state", "start", "update"], "data/crypto.gd"),
    ("Crypto", ["constant_time_compare", "generate_random_bytes", "hmac_digest"], "data/crypto.gd"),
    ("RegEx", ["clear", "compile", "create_from_string", "get_group_count", "get_names", "get_pattern", "is_valid",
               "search", "search_all", "sub"], "regex/methods.gd"),
    ("RegExMatch", ["get_end", "get_group_count", "get_start", "get_string", "names", "strings", "subject"], "regex/methods.gd"),
    ("RandomNumberGenerator", ["rand_weighted", "randf", "randf_range", "randfn", "randi", "randi_range",
                               "randomize", "seed", "state"], "regex/random.gd"),
]
BUILTIN_METHODS = [
    ("NodePath", ["is_absolute", "get_name_count", "get_name", "get_subname_count", "get_subname",
                  "get_concatenated_names", "get_concatenated_subnames", "slice", "get_as_property_path", "hash",
                  "is_empty"], "strings/rest.gd"),
    ("Callable", ["create", "callv", "is_null", "is_custom", "is_standard", "is_valid", "get_object", "get_object_id",
                  "get_method", "get_argument_count", "get_bound_arguments_count", "get_bound_arguments",
                  "get_unbound_arguments_count", "hash", "bindv", "unbind", "call", "call_deferred", "bind"],
     "containers/callables.gd"),
    ("Signal", ["is_null", "get_object", "get_object_id", "get_name", "connect", "disconnect", "is_connected",
                "get_connections", "has_connections", "emit"], "containers/callables.gd"),
    ("RID", ["is_valid", "get_id"], "bytes/values.gd"),
]
# The types whose every method is compared, with ordinary and odd values.
MATHS = ["Vector2", "Vector2i", "Rect2", "Rect2i", "Vector3", "Vector3i", "Transform2D", "Vector4", "Vector4i", "Plane",
         "Quaternion", "AABB", "Basis", "Transform3D", "Projection", "Color"]
# The methods of text that strings/methods.gd leaves to rest.gd, as the static ones.
REST = {"format", "join", "to_multibyte_char_buffer"}
# The methods of PackedByteArray that bytes/methods.gd calls by a name in two parts.
ENCODED = {"encode_": "", "decode_": "", "to_": "_array"}
# What the other libraries compress is valid, but not the same as Godot's.
UNVERIFIED = {"compress"}
FUNCTIONS = [
    (["sin", "cos", "tan", "sinh", "cosh", "tanh", "asin", "acos", "atan", "atan2", "asinh", "acosh", "atanh", "sqrt",
      "fmod", "fposmod", "posmod", "floor", "floorf", "floori", "ceil", "ceilf", "ceili", "round", "roundf", "roundi",
      "abs", "absf", "absi", "sign", "signf", "signi", "snapped", "snappedf", "snappedi", "pow", "log", "exp", "is_nan",
      "is_inf", "is_equal_approx", "is_zero_approx", "is_finite", "ease", "step_decimals", "lerp", "lerpf",
      "cubic_interpolate", "cubic_interpolate_angle", "cubic_interpolate_in_time", "cubic_interpolate_angle_in_time",
      "bezier_interpolate", "bezier_derivative", "angle_difference", "lerp_angle", "inverse_lerp", "remap",
      "smoothstep", "move_toward", "rotate_toward", "deg_to_rad", "rad_to_deg", "linear_to_db", "db_to_linear", "wrap",
      "wrapi", "wrapf", "max", "maxf", "min", "minf", "clamp", "clampi", "clampf", "nearest_po2", "pingpong"],
     "maths/rest.gd"),
    (["print", "var_to_bytes", "bytes_to_var"], "core/values.gd"),
    (["maxi", "mini", "str"], "relay/relay.gd"),
    (["is_same"], "containers/rest.gd"),
    (["seed", "var_to_str"], "containers/methods.gd"),
    (["var_to_bytes_with_objects", "bytes_to_var_with_objects", "rid_allocate_id", "rid_from_int64", "typeof"],
     "bytes/values.gd"),
    (["str_to_var", "type_convert", "error_string", "print_rich", "print_verbose", "printt", "prints", "printraw",
      "printerr", "push_error", "push_warning", "randi", "randf", "randi_range", "randf_range", "randfn",
      "rand_from_seed", "randomize", "weakref", "instance_from_id", "is_instance_id_valid"], "bytes/text.gd"),
    (["is_instance_valid"], "changes/world.gd"),
    (["hash", "type_string"], "gdscript/members.gd"),
]


def count(items, passes):
    items = list(items)
    return {"passed": sum(map(passes, items)), "total": len(items)}


def check_used(names, source):
    text = (HERE / source).read_text(encoding="utf-8")
    missing = [name for name in names if name not in text]
    if missing:
        raise SystemExit(f"{source} doesn't use {missing}")


def part_of(name):
    """What bytes/methods.gd has of a method: its name, or its middle when a prefix is added to it."""
    for start, end in ENCODED.items():
        kind = name.removeprefix(start).removesuffix(end)
        if name == start + kind + end and "var" not in kind and name != "to_byte_array":
            return f'"{kind}"'
    return name


def members(cls):
    """Each property once, without the methods that read and write it."""
    properties = cls.get("properties", [])
    accessors = {p.get(key) for p in properties for key in ("getter", "setter")}
    return ({p["name"] for p in properties}
            | {m["name"] for m in cls.get("methods", []) if m["name"] not in accessors}
            | {s["name"] for s in cls.get("signals", [])})


def measure_api(api):
    classes = {c["name"]: c for c in api["classes"] if c["api_type"] == "core"}

    def bases(name):
        while name in classes:
            yield name
            name = classes[name].get("inherits")

    def area(name):
        if name in CORE:
            return "Objects and resources"
        chain = list(bases(name))
        # The closest base decides: a Viewport is rendering, a Window is UI.
        for base in chain:
            for title, roots in AREAS:
                if base in roots:
                    return title
        return OTHER

    verified = {}
    for name, used, source in VERIFIED:
        check_used(used, source)
        unknown = set(used) - members(classes[name])
        if unknown:
            raise SystemExit(f"Godot's {name} has no {sorted(unknown)}")
        verified.setdefault(name, set()).update(used)
    rows = {title: {"area": title, "classes": 0, "classes_used": 0, "members": 0, "members_verified": 0}
            for title in [*(title for title, _ in reversed(AREAS)), OTHER]}
    for name, cls in classes.items():
        row = rows[area(name)]
        row["classes"] += 1
        row["classes_used"] += name in verified
        row["members"] += len(members(cls))
        row["members_verified"] += len(verified.get(name, ()))

    builtins = {c["name"]: {m["name"] for m in c.get("methods", [])} for c in api["builtin_classes"]}
    for name, used, source in BUILTIN_METHODS:
        check_used(used, source)
        if set(used) - builtins[name]:
            raise SystemExit(f"Godot's {name} lacks one of {used}")
    verified_builtins = sum(len(used) for _, used, _ in BUILTIN_METHODS)
    for cls in api["builtin_classes"]:
        if cls["name"] in MATHS:
            methods = cls["methods"]
            check_used([f'"{m["name"]}"' for m in methods if not m["is_static"]], "maths/methods.gd")
            check_used([f'{cls["name"]}.{m["name"]}' for m in methods if m["is_static"]], "maths/rest.gd")
            verified_builtins += len(methods)
        elif cls["name"] in ("String", "StringName"):
            methods = cls["methods"]
            rest = [m["name"] for m in methods if m["is_static"] or m["name"] in REST]
            check_used([f'"{m["name"]}"' for m in methods if m["name"] not in rest], "strings/methods.gd")
            check_used([f".{name}(" for name in rest], "strings/rest.gd")
            verified_builtins += len(methods)
        elif cls["name"] in ("Array", "Dictionary") or cls["name"].startswith("Packed"):
            used = builtins[cls["name"]] - UNVERIFIED
            # What only PackedByteArray has.
            bytes_only = used - builtins["PackedInt32Array"] if cls["name"] == "PackedByteArray" else set()
            bytes_only |= used & {"to_byte_array"}
            check_used([f'"{name}"' for name in used - bytes_only], "containers/methods.gd")
            check_used([part_of(name) for name in bytes_only], "bytes/methods.gd")
            verified_builtins += len(used)
    functions = {f["name"] for f in api["utility_functions"]}
    for used, source in FUNCTIONS:
        check_used(used, source)
        if set(used) - functions:
            raise SystemExit(f"Godot lacks one of {used}")
    nodes = sorted(name for name, c in classes.items() if c["is_instantiable"] and "Node" in bases(name))
    return {
        "areas": list(rows.values()),
        "builtin_methods": {"passed": verified_builtins,
                            "total": sum(map(len, builtins.values()))},
        "functions": {"passed": sum(len(used) for used, _ in FUNCTIONS), "total": len(functions)},
    }, nodes


def project(folder, script=None, node="Node2D"):
    folder.mkdir()
    (folder / "project.godot").write_text(
        'config_version=5\n\n[application]\nconfig/name="Probe"\nrun/main_scene="res://world.tscn"\n',
        encoding="utf-8", newline="\n")
    scene = "[gd_scene format=3]\n\n"
    if script is not None:
        (folder / "probe.gd").write_text(script, encoding="utf-8", newline="\n")
        scene += '[ext_resource type="Script" path="res://probe.gd" id="1"]\n\n'
    scene += f'[node name="Probe" type="{node}"]\n'
    if script is not None:
        scene += 'script = ExtResource("1")\n'
    (folder / "world.tscn").write_text(scene, encoding="utf-8", newline="\n")
    return folder


def run(command, env, cwd=None):
    result = subprocess.run(command, env=env, cwd=cwd, capture_output=True, timeout=30)
    return (result.returncode, result.stdout.decode("utf-8", "replace").replace("\r\n", "\n"),
            result.stderr.decode("utf-8", "replace"))


def measure_language(tmp, env):
    def check(item):
        index, (group, name, script) = item
        folder = project(tmp / f"language-{index}", script)
        home = str(folder)
        godot = dict(env, APPDATA=home, LOCALAPPDATA=home, XDG_DATA_HOME=home, XDG_CONFIG_HOME=home,
                     XDG_CACHE_HOME=home)
        args = ["--path", folder, "--quit-after", "3", "--", "0"]
        code, expected, errors = run([env["GODOT_EXE"], "--headless", "--no-header", *args], godot)
        if code or not expected.strip() or "SCRIPT ERROR" in errors:
            raise SystemExit(f"Godot can't run {name!r}:\n{expected}{errors}")
        code, actual, _ = run([ENGINE, *args], env)
        return {"group": group, "name": name, "passed": code == 0 and actual == expected}

    with ThreadPoolExecutor(4) as pool:
        return list(pool.map(check, enumerate(LANGUAGE)))


def measure_tests():
    root = gdscript.prepare()
    suites = []
    with ThreadPoolExecutor(os.cpu_count() or 1) as pool:
        for suite in SUITES:
            scripts = [out.with_suffix(".gd") for out in sorted((root / suite).rglob("*.out"))]
            if not scripts:
                raise SystemExit(f"no test in {suite}")
            results = pool.map(lambda script: gdscript.run(root, script), scripts)
            suites.append({"suite": suite, **count(results, lambda result: result[1] == "passed")})
    return suites


def measure_nodes(tmp, env, nodes):
    def loads(name):
        return run([ENGINE, "--path", project(tmp / f"node-{name}", node=name), "--", "0"], env)[0] == 0

    with ThreadPoolExecutor(os.cpu_count() or 1) as pool:
        return [name for name, loaded in zip(nodes, pool.map(loads, nodes)) if loaded]


def measure():
    with tempfile.TemporaryDirectory(dir=TARGET, ignore_cleanup_errors=True) as folder:
        tmp = Path(folder)
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        build = run([env["GODOT_EXE"], "--version"], env)[1].strip()
        if build != BUILD:
            raise SystemExit(f"expected {BUILD}, got {build!r}")
        code, _, errors = run([env["GODOT_EXE"], "--headless", "--dump-extension-api"], env, cwd=tmp)
        if code:
            raise SystemExit(f"API dump failed: {errors}")
        api, nodes = measure_api(json.loads((tmp / "extension_api.json").read_text(encoding="utf-8")))
        return {
            "engine": tomllib.loads((ROOT / "engine/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"],
            "godot": BUILD,
            "projects": len(CASES),
            "gdscript_tests": measure_tests(),
            "language": measure_language(tmp, env),
            "nodes": {"loaded": measure_nodes(tmp, env, nodes), "total": len(nodes)},
            "api": api,
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail when coverage.json is out of date")
    args = parser.parse_args()
    text = json.dumps(measure(), indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != text:
            (TARGET / "conformance" / "coverage.json").write_text(text, encoding="utf-8", newline="\n")
            raise SystemExit("coverage.json is out of date. Run python -B engine/conformance/coverage.py.\n" + text)
        print("coverage.json is up to date")
    else:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")
        print(text)


if __name__ == "__main__":
    main()
