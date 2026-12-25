extends RefCounted
## Tells the host what the SpriteFrames panel and the editor of regions show.
## The host reads and writes the files itself.

## Larger images are shrunk: their parts then fall between two pixels.
const LONGEST := 4096

## A name for the image of a texture: another one once its file changed.
static func key(texture: Texture2D) -> String:
	if not texture:
		return ""
	var file := texture.resource_path
	return "%s|%d" % [file if not file.is_empty() else str(texture.get_instance_id()), FileAccess.get_modified_time(file) if FileAccess.file_exists(file) else 0]

## The image of a texture, {size, png}, or an empty one for what has no pixels.
static func picture(texture: Texture2D) -> Dictionary:
	var image := texture.get_image() if texture else null
	if not image or image.is_empty():
		return {"size": [0, 0], "png": ""}
	image = image.duplicate()
	if image.is_compressed():
		image.decompress()
	image.convert(Image.FORMAT_RGBA8)
	image.clear_mipmaps()
	var size := [image.get_width(), image.get_height()]
	var longest := maxi(image.get_width(), image.get_height())
	if longest > LONGEST:
		image.resize(maxi(1, image.get_width() * LONGEST / longest), maxi(1, image.get_height() * LONGEST / longest), Image.INTERPOLATE_BILINEAR)
	return {"size": size, "png": Marshalls.raw_to_base64(image.save_png_to_buffer())}

## The images that `known` lacks, by their keys.
static func pictures(textures: Array, known: Array) -> Dictionary:
	var found := {}
	for texture: Texture2D in textures:
		var name := key(texture)
		if not name.is_empty() and not name in known and not found.has(name):
			found[name] = picture(texture)
	return found

## The animations and the image of each frame: a part of `whole`, which `textures` gathers.
static func describe(frames: SpriteFrames, textures: Array) -> Array:
	var clips := []
	for name in frames.get_animation_names():
		var list := []
		for index in frames.get_frame_count(name):
			list.append(_frame(frames.get_frame_texture(name, index), frames.get_frame_duration(name, index), textures))
		clips.append({"name": name, "speed": frames.get_animation_speed(name), "looped": frames.get_animation_loop_mode(name), "frames": list})
	return clips

static func _frame(texture: Texture2D, duration: float, textures: Array) -> Dictionary:
	var whole := texture
	var region := Rect2(Vector2.ZERO, texture.get_size() if texture else Vector2.ZERO)
	var label := texture.resource_path.get_file() if texture else ""
	# A part of a part is a part of the whole.
	while whole is AtlasTexture and (whole as AtlasTexture).atlas:
		var part := whole as AtlasTexture
		if whole == texture:
			region = Rect2(part.region.position, part.region.size if part.region.has_area() else part.atlas.get_size())
		else:
			region.position += part.region.position
		whole = part.atlas
		label = whole.resource_path.get_file()
	if whole and not whole in textures:
		textures.append(whole)
	return {"picture": key(whole), "region": [region.position.x, region.position.y, region.size.x, region.size.y], "label": label, "duration": duration}

## What the editor of regions shows of a node or of a resource: its image, its
## region, and the margins that it cuts in nine, if it does.
static func describe_region(object: Object, property: String) -> Dictionary:
	var texture := object.get("atlas" if object is AtlasTexture else "texture") as Texture2D
	if not texture:
		return {"error": "Choisissez d’abord une texture."}
	var region: Rect2 = object.get(property)
	# Godot shows the whole image as long as no region is set.
	if region == Rect2():
		region = Rect2(Vector2.ZERO, texture.get_size())
	var margins := []
	for side: String in ["left", "top", "right", "bottom"]:
		var name := ("patch_margin_" if object is NinePatchRect else "texture_margin_") + side
		if object is NinePatchRect or object is StyleBoxTexture:
			margins.append([name, float(object.get(name))])
	return {"picture": key(texture), "region": [region.position.x, region.position.y, region.size.x, region.size.y], "margins": margins, "texture": texture}
