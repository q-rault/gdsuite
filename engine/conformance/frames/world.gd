extends Node

signal told(a, b)

var frame := 0

func _ready():
	get_tree().process_frame.connect(_on_frame)
	get_tree().physics_frame.connect(func(): print("physics frame ", Engine.get_physics_frames(), " ", Engine.is_in_physics_frame()))
	story()
	print("ready is over")

func _on_frame():
	frame += 1
	print("frame ", frame, " ", Engine.get_process_frames(), " ", get_tree().paused)

func slow(frames: int) -> String:
	for i in frames:
		await get_tree().process_frame
	return "slow %d" % frames

func story():
	print("story starts")
	await get_tree().process_frame
	print("one frame later")
	print(await slow(2))
	later.call_deferred("deferred")
	await get_tree().physics_frame
	print("a physics frame later")
	var timer := get_tree().create_timer(0.05)
	print("timer ", timer.time_left)
	await timer.timeout
	print("timer is done ", timer.time_left <= 0)
	get_tree().paused = true
	await get_tree().create_timer(0.03).timeout
	print("pausable timers wait")
	var waiting := get_tree().create_timer(0.01, false)
	waiting.timeout.connect(func(): print("after the pause"))
	await get_tree().process_frame
	await get_tree().process_frame
	get_tree().paused = false
	$A.process_mode = Node.PROCESS_MODE_DISABLED
	print($A.can_process(), " ", $A/B.can_process(), " ", $C.can_process())
	await get_tree().process_frame
	$A.process_mode = Node.PROCESS_MODE_INHERIT
	$A.process_priority = 9
	$Late.set_process(false)
	print($Late.is_processing(), " ", $Late.is_physics_processing())
	emitter.call_deferred()
	print("told ", await told)
	$A.queue_free()
	print($A.is_queued_for_deletion(), " ", get_node_or_null("A") != null)
	await get_tree().process_frame
	print(get_node_or_null("A"))
	var extra := Node.new()
	add_child(extra)
	extra.tree_exited.connect(func(): print("extra left"))
	extra.queue_free()
	await extra.tree_exited
	print("before quitting")
	get_tree().quit(3)
	await get_tree().process_frame
	print("never")

func later(what: String):
	print("later ", what)
	later_again.call_deferred(1)

func later_again(n: int):
	print("later again ", n)

func emitter():
	told.emit(1, "two")

func _exit_tree():
	print("world leaves")
