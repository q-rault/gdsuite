class_name Hud
extends CanvasLayer
## Health and coins, at the top of the screen.

@onready var health_bar: ProgressBar = $Health
@onready var coins_label: Label = $Coins
@onready var best_label: Label = $Best


func _ready() -> void:
	GameState.hud = self


func follow(player: Player) -> void:
	health_bar.max_value = Player.MAX_HEALTH
	player.health_changed.connect(show_health)
	show_health(player.health)


func show_health(value: int) -> void:
	health_bar.value = value


func show_coins(count: int) -> void:
	coins_label.text = str(count)
	best_label.text = "Best: %d" % GameState.best_score
