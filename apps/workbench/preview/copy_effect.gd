class_name CopyEffect
extends CompositorEffect
## Copies the finished scene images to a shared one in the same GPU frame. It
## belongs to a tiny outer viewport, which Godot draws right after its children.
## Each view goes to its own place: [texture RID, position, size].

var views: Array = []
var target: RID

func _init() -> void:
	effect_callback_type = EFFECT_CALLBACK_TYPE_POST_TRANSPARENT

func _render_callback(_type: int, _data: RenderData) -> void:
	if not target.is_valid():
		return
	var rd := RenderingServer.get_rendering_device()
	if not rd.texture_is_valid(target):
		return
	for view: Array in views:
		var from := RenderingServer.texture_get_rd_texture(view[0])
		var at: Vector2i = view[1]
		var size: Vector2i = view[2]
		if rd.texture_is_valid(from) and size.x > 0 and size.y > 0:
			rd.texture_copy(from, target, Vector3.ZERO, Vector3(at.x, at.y, 0),
				Vector3(size.x, size.y, 1), 0, 0, 0, 0)
