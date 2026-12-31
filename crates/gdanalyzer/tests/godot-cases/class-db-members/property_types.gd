extends Control


func f(n: NavigationPolygon) -> void:
	var mode: String = layout_mode
	var outlines: String = n.outlines
	print(mode, outlines)
