# Each error ends one function: the engine, the signals, the deferred calls and
# the coroutines go on with what follows.
extends Node

signal hit(amount)
signal resumed

var frames := 0
var steps := 0


func _ready():
	hit.connect(broken)
	hit.connect(func(amount): print("lambda ", amount, amount.size()))
	hit.connect(two)
	hit.connect(counted)
	hit.emit(4)
	print("emitted")
	broken.call_deferred(1)
	two.call_deferred(1)
	typed.call_deferred("text")
	call_deferred("missing", 1)
	counted.call_deferred(5)
	waits()
	resumed.emit()
	print("text ", await late_text(), "|")
	var late = await late_number()
	print("number ", late)
	get_tree().create_timer(0.02).timeout.connect(func(): print(get("frames").missing))
	var tween_target = null
	tween_target.stop()
	print("never printed")


func broken(amount):
	print("broken ", amount)
	var nothing = null
	nothing.take(amount)
	print("never printed")


func two(_a, _b):
	print("never printed")


func typed(_a: int):
	print("never printed")


func counted(amount):
	print("counted ", amount)


func waits():
	await resumed
	print("resumed")
	broken(2)
	print("after broken")
	var number = 1
	number.grow()
	print("never printed")


func late_text() -> String:
	await get_tree().process_frame
	var nothing = null
	return nothing.text


func late_number() -> int:
	await get_tree().process_frame
	return fails()


func fails():
	return {}.missing


func _process(_delta):
	frames += 1
	if frames > 4:
		return
	print("frame ", frames)
	get_node("Part").missing = frames
	print("never printed")


func _physics_process(_delta):
	steps += 1
	if steps == 2:
		$Part.free()
		print(get_node_or_null("Part"))
		$Part.show()


func _exit_tree():
	print("exit ", frames, " ", steps)
	Callable(self, "missing").call()
