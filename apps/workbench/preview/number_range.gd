extends RefCounted
## How far and how fast the pointer drags a number of the inspector, from the
## range hint of its property, such as "0,1,0.01,or_greater".

const NUMBERS := [TYPE_INT, TYPE_FLOAT, TYPE_VECTOR2, TYPE_VECTOR3, TYPE_VECTOR4, TYPE_VECTOR2I, TYPE_VECTOR3I]
const WHOLE := [TYPE_INT, TYPE_VECTOR2I, TYPE_VECTOR3I]

## null when the value is not a plain number, such as a set of layers.
## `less` and `greater`: a value may pass that end. `slider`: the field shows how
## far the value is between the ends. `pixel`: the change per pixel without a slider.
static func describe(info: Dictionary) -> Variant:
	var type := int(info.type)
	var hint := int(info.hint)
	if not type in NUMBERS or (type == TYPE_INT and not hint in [PROPERTY_HINT_NONE, PROPERTY_HINT_RANGE]):
		return null
	var whole := type in WHOLE
	var free := {"min": 0.0, "max": 0.0, "step": 1.0 if whole else 0.01, "less": true, "greater": true,
		"slider": false, "pixel": 0.25 if whole else 0.01}
	var parts := str(info.hint_string).split(",")
	if hint != PROPERTY_HINT_RANGE or parts.size() < 2 or not parts[0].strip_edges().is_valid_float() or not parts[1].strip_edges().is_valid_float():
		return free
	var step := float(parts[2]) if parts.size() > 2 and parts[2].strip_edges().is_valid_float() else (1.0 if whole else 0.001)
	var options := Array(parts.slice(2)).map(func(part: String) -> String: return part.strip_edges())
	# The property holds radians and its hint gives degrees.
	var unit := PI / 180.0 if "radians_as_degrees" in options or "radians" in options else 1.0
	var pixel: float = free.pixel
	if "suffix:px" in options:
		pixel = 1.0
	elif unit != 1.0:
		pixel = unit
	return {"min": _decimal(parts[0]) * unit, "max": _decimal(parts[1]) * unit, "step": maxf(snappedf(step, 0.0000001), 0.0) * unit,
		"less": "or_less" in options, "greater": "or_greater" in options,
		"slider": float(parts[1]) > float(parts[0]) and not "hide_slider" in options and not "hide_control" in options, "pixel": pixel, "degrees": unit != 1.0}

## A shader keeps its bounds in 32 bits: its 0.1 comes as 0.100000001490116.
static func _decimal(text: String) -> float:
	return snappedf(float(text), 0.0000001)
