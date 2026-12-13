class_name GameSession
extends RefCounted

var player_name: String
var score := 0
var _service: ScoreService


func _init(name: String, service: ScoreService) -> void:
	player_name = name
	_service = service


func add_points(points: int) -> void:
	score += points


func finish() -> bool:
	if score <= 0:
		return false
	return _service.save_score(player_name, score)


func is_new_record() -> bool:
	return score > _service.high_score()
