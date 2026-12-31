extends Control


func f(c: Control) -> void:
	c._set_position(Vector2.ZERO)
	c._set_position()
	super._set_position(Vector2.ZERO)
	print(c._set_position)
	c._absent()
