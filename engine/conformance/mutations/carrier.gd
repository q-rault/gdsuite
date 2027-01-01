extends Node2D

signal moved

func _enter_tree():
	print("enter ", name, " ", global_position)

func _ready():
	moved.connect(report)
	moved.connect(shift)
	call_deferred("transfer")
	print("ready ", name)

func transfer():
	move_child(get_node("A"), 1)
	print("first ", get_child(0).name)
	reparent(get_node("../../Ship"))
	moved.emit()
	print("shifted ", global_position)
	reparent(get_node("../../Dock"), false)
	queue_free()
	call_deferred("report")
	print("queued ", is_queued_for_deletion())

func shift():
	position += Vector2(OS.get_cmdline_user_args()[0].to_int(), 1)

func report():
	print("report ", position, " ", global_position, " ", is_queued_for_deletion())

func _exit_tree():
	print("exit ", name, " ", global_position)
