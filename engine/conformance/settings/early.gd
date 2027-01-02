extends Node
func _init():
	print("early init ", ProjectSettings.get_changed_settings().size())
	ProjectSettings.settings_changed.connect(func(): print("early sees a change"))
func _ready():
	print(name, " ready ", ProjectSettings.get_setting("mine/over"))
