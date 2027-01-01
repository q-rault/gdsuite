extends Resource

const Stats = preload("res://stats.gd")

@export var power := 1
@export var tags: Array[String] = []
@export var bonus: Stats

func total() -> int:
	return power + (bonus.total() if bonus else 0)
