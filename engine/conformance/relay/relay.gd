extends AudioStreamPlayer2D

var x = 40
var y = 90
var score = 0
var goal = 260

func _ready():
	for action in OS.get_cmdline_user_args():
		step(action)

func _input(event):
	if event.is_action_pressed("ui_left"):
		step("ui_left")
	if event.is_action_pressed("ui_right"):
		step("ui_right")
	if event.is_action_pressed("ui_up"):
		step("ui_up")
	if event.is_action_pressed("ui_down"):
		step("ui_down")

func step(action):
	var nx = x
	var ny = y
	if action == "ui_left":
		nx = maxi(20, x - 20)
	if action == "ui_right":
		nx = mini(300, x + 20)
	if action == "ui_up":
		ny = maxi(30, y - 20)
	if action == "ui_down":
		ny = mini(150, y + 20)
	if Rect2(150, 60, 20, 60).has_point(Vector2(nx, ny)):
		nx = x
		ny = y
	x = nx
	y = ny
	if x == goal:
		if y == 90:
			score = score + 1
			goal = 320 - goal
			play()
	print(action, " ", x, " ", y, " ", score)
	FileAccess.open("user://relay.txt", FileAccess.WRITE).store_string(str(x, ",", y, ",", score))
	queue_redraw()

func _draw():
	draw_rect(Rect2(0, 0, 320, 180), Color("10192c"))
	draw_rect(Rect2(10, 20, 300, 140), Color("20374b"))
	draw_rect(Rect2(150, 60, 20, 60), Color("0d1426"))
	draw_rect(Rect2(154, 64, 12, 52), Color("456579"))
	draw_rect(Rect2(goal - 9, 81, 18, 18), Color("d97638"))
	draw_rect(Rect2(goal - 5, 85, 10, 10), Color("ffdb75"))
	draw_rect(Rect2(x - 7, y - 5, 14, 14), Color("10192c"))
	draw_rect(Rect2(x - 7, y - 7, 14, 14), Color("64ebcb"))
	draw_rect(Rect2(x + 1, y - 4, 4, 4), Color("10192c"))
	draw_rect(Rect2(10, 8, 300, 5), Color("30465c"))
	draw_rect(Rect2(10, 8, mini(score * 30, 300), 5), Color("ffdb75"))
