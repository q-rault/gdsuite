extends RefCounted

static var lines: Array[String] = []

static func flush():
	for line in lines:
		print("  ", line)
	lines.clear()
