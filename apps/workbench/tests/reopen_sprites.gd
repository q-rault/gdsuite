extends SceneTree
## Reopens the files of the `sprites` and `region` tests in Godot, checks them,
## and saves them again to compare.

func _initialize() -> void:
	var folder := OS.get_cmdline_user_args()[0]
	var regions := OS.get_cmdline_user_args()[1] == "region"
	var name := "parts" if regions else "level"
	var scene := _open("res://sprites/%s.tscn" % name, "%s/%s.tscn" % [folder, name])
	var frames := load("res://sprites/coin.tres") as SpriteFrames
	if not scene or not frames or ResourceSaver.save(frames, folder + "/coin.tres") != OK:
		print("SPRITES GODOT FAIL a file does not open")
		quit(1)
		return
	var valid := _regions(scene) if regions else _frames(scene, frames)
	print("SPRITES GODOT %s %s" % ["PASS" if valid else "FAIL", name])
	scene.free()
	quit(0 if valid else 1)

func _frames(scene: Node, coin: SpriteFrames) -> bool:
	var slime := scene.get_node("Slime") as AnimatedSprite2D
	var made := slime.sprite_frames
	return made.get_animation_names() == PackedStringArray(["bond", "repos"]) and made.get_frame_count("bond") == 6 \
		and made.get_animation_speed("bond") == 12.0 and made.get_animation_loop_mode("bond") == SpriteFrames.LOOP_NONE \
		and (made.get_frame_texture("bond", 5) as AtlasTexture).region == Rect2(160, 0, 32, 32) \
		and (made.get_frame_texture("repos", 0) as AtlasTexture).region == Rect2(32, 32, 32, 32) \
		and made.get_frame_duration("repos", 1) == 0.25 and slime.autoplay == "bond" and slime.animation == &"bond" \
		and coin.get_animation_speed("brille") == 8.0 and (scene.get_node("Coin") as AnimatedSprite2D).animation == &"brille"

func _regions(scene: Node) -> bool:
	var board := scene.get_node("Board") as NinePatchRect
	return (scene.get_node("Gem") as Sprite2D).region_rect == Rect2(36, 4, 24, 24) \
		and board.region_rect == Rect2(0, 32, 48, 32) and board.patch_margin_left == 8 and board.patch_margin_bottom == 8 \
		and ((scene.get_node("Icon") as Sprite2D).texture as AtlasTexture).region == Rect2(98, 2, 28, 28)

func _open(path: String, copy: String) -> Node:
	var file := load(path) as PackedScene
	if not file:
		return null
	var scene := file.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var packed := PackedScene.new()
	packed.pack(scene)
	ResourceSaver.save(packed, copy)
	return scene
