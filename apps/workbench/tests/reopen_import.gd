extends SceneTree
## Loads what Workbench imported again, once Godot imported the project itself.

func _init() -> void:
	var texture := load("res://stage/tiles_albedo.webp") as Texture2D
	var sound := load("res://coin/sound_coin.wav") as AudioStreamWAV
	var model := (load("res://enemy/enemy.glb") as PackedScene).instantiate()
	var checks := {
		"size": texture.get_width() == 48,
		"compression": texture.get_image().is_compressed(),
		"mono": not sound.stereo,
		"rate": sound.mix_rate == 22050,
		"model": _height(model) > 1.0,
		"new picture": load("res://import/nouveau.webp") is Texture2D,
	}
	print("model height ", _height(model))
	model.free()
	var failed := checks.keys().filter(func(name: String) -> bool: return not checks[name])
	print("IMPORT GODOT %s" % ("PASS the engine reads every import" if failed.is_empty() else "FAIL %s" % [failed]))
	quit(0 if failed.is_empty() else 1)

func _height(node: Node) -> float:
	var height := 0.0
	for mesh: MeshInstance3D in node.find_children("*", "MeshInstance3D", true, false):
		var place := Transform3D.IDENTITY
		var at: Node = mesh
		while at is Node3D:
			place = (at as Node3D).transform * place
			at = at.get_parent()
		height = maxf(height, (place * mesh.get_aabb()).size.y)
	return height
