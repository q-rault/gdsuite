extends RefCounted
## The Gradient and Curve resources as the inspector draws and edits them: their
## points as plain numbers, and what a changed point changes in the saved file.

## The last name of an edit that gives every point of a gradient or a curve.
const POINTS := "ramp"

## What the host draws, or null for another resource. The points come in the
## order Godot saves them.
static func describe(resource: Resource) -> Variant:
	if resource is Gradient:
		var gradient := resource as Gradient
		var points := []
		for index in mini(gradient.offsets.size(), gradient.colors.size()):
			var color := gradient.colors[index]
			points.append([gradient.offsets[index], color.r, color.g, color.b, color.a])
		return {"kind": "gradient", "points": points, "mode": gradient.interpolation_mode, "space": gradient.interpolation_color_space}
	if resource is Curve:
		var curve := resource as Curve
		var points := []
		for index in curve.point_count:
			var at := curve.get_point_position(index)
			points.append([at.x, at.y, curve.get_point_left_tangent(index), curve.get_point_right_tangent(index),
				curve.get_point_left_mode(index), curve.get_point_right_mode(index)])
		return {"kind": "curve", "points": points, "limits": [curve.min_domain, curve.max_domain, curve.min_value, curve.max_value]}
	return null

## The inspector rows of a gradient's points. Godot lists a curve's itself.
static func point_infos(gradient: Gradient) -> Array:
	var infos := []
	for index in mini(gradient.offsets.size(), gradient.colors.size()):
		infos.append({"name": "point_%d/offset" % index, "type": TYPE_FLOAT, "usage": PROPERTY_USAGE_DEFAULT,
			"hint": PROPERTY_HINT_NONE, "hint_string": "", "value": gradient.offsets[index]})
		infos.append({"name": "point_%d/color" % index, "type": TYPE_COLOR, "usage": PROPERTY_USAGE_DEFAULT,
			"hint": PROPERTY_HINT_NONE, "hint_string": "", "value": gradient.colors[index]})
	return infos

## Whether an edit of this property goes through `changed`: Godot saves a
## curve's points and limits, and a gradient's points, under other names.
static func handles(object: Object, name: String) -> bool:
	return object is Curve or (object is Gradient and (name == POINTS or name.begins_with("point_")))

## A copy of the resource with the edit made, or null when it does not fit.
## `field` turns the host's value into one of a Godot type.
static func changed(object: Resource, name: String, raw: Variant, field: Callable) -> Resource:
	var copy := object.duplicate() as Resource
	if name == POINTS:
		if not raw is Array:
			return null
		var width := 5 if copy is Gradient else 6
		for point: Variant in raw:
			if not point is Array or point.size() != width \
					or not point.all(func(value: Variant) -> bool: return (value is float or value is int) and is_finite(float(value))):
				return null
	if copy is Gradient:
		return copy if _change_gradient(copy, name, raw, field) else null
	var curve := copy as Curve
	if name == POINTS:
		curve.clear_points()
		for point: Array in raw:
			curve.add_point(Vector2(point[0], point[1]), point[2], point[3], int(point[4]), int(point[5]))
		return curve
	for info in curve.get_property_list():
		if str(info.name) == name:
			var value: Variant = field.call(int(info.type), raw)
			if value == null:
				return null
			curve.set(name, value)
			return curve
	return null

static func _change_gradient(gradient: Gradient, name: String, raw: Variant, field: Callable) -> bool:
	var points := []
	if name == POINTS:
		if raw.is_empty():
			return false
		for point: Array in raw:
			points.append([clampf(point[0], 0.0, 1.0), Color(point[1], point[2], point[3], point[4])])
	else:
		for index in mini(gradient.offsets.size(), gradient.colors.size()):
			points.append([gradient.offsets[index], gradient.colors[index]])
		var index := int(name.get_slice("/", 0).trim_prefix("point_"))
		if index < 0 or index >= points.size():
			return false
		var offset := name.get_slice("/", 1) == "offset"
		var value: Variant = field.call(TYPE_FLOAT if offset else TYPE_COLOR, raw)
		if value == null:
			return false
		points[index][0 if offset else 1] = clampf(value, 0.0, 1.0) if offset else value
	# Godot sorts the points when it draws the gradient.
	points.sort_custom(func(a: Array, b: Array) -> bool: return a[0] < b[0])
	gradient.offsets = PackedFloat32Array(points.map(func(point: Array) -> float: return point[0]))
	gradient.colors = PackedColorArray(points.map(func(point: Array) -> Color: return point[1]))
	return true
