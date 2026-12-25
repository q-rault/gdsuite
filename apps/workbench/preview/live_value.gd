extends RefCounted
## The value the pointer is choosing in the inspector, shown on the live scene
## while the drag lasts. The scene file does not change: the values from before
## come back unless the drag ends in an edit.

## What is being changed, or "" for nothing.
var key := ""
var object: Object
## The properties from before the drag, and those it shows.
var saved := {}
var shown := {}

## Remembers what the properties hold, once per drag.
func begin(target: Object, name: String, properties: Array) -> void:
	if key == name and object == target:
		return
	end()
	key = name
	object = target
	for property: String in properties:
		saved[property] = target.get(property)

func show(values: Dictionary) -> void:
	shown = values
	_apply(values)

## Puts the scene's values back for a moment, such as to compute an edit.
func pause() -> void:
	_apply(saved)

func resume() -> void:
	_apply(shown)

func end() -> void:
	pause()
	drop()

## Forgets the drag: the scene that was changed is gone.
func drop() -> void:
	key = ""
	object = null
	saved = {}
	shown = {}

func _apply(values: Dictionary) -> void:
	if is_instance_valid(object):
		for property: String in values:
			object.set(property, values[property])
