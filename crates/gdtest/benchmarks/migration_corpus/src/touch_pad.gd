class_name TouchPad
extends Node2D

# A touch control: it records the touches, drags and mouse moves it receives.

var touching := {}
var last_touch := Vector2.ZERO
var taps := 0
var double_taps := 0
var drags := 0
var dragged := Vector2.ZERO
var mouse_position := Vector2.ZERO
var mouse_moves := 0
var mouse_down := false


func _input(event: InputEvent) -> void:
	if event is InputEventScreenTouch:
		touching[event.index] = event.pressed
		last_touch = event.position
		if event.pressed:
			taps += 1
			if event.double_tap:
				double_taps += 1
	elif event is InputEventScreenDrag:
		drags += 1
		dragged += event.relative
		last_touch = event.position
	elif event is InputEventMouseMotion:
		mouse_moves += 1
		mouse_position = event.position
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		mouse_down = event.pressed
