extends Resource

enum Kind { PLAIN, RARE = 7 }

const START := 2

@export var label := "none"
@export var kind := Kind.PLAIN
@export_range(0, 10) var level := START + 1
@export_storage var kept: int
@export var untyped = null
var hidden := 1
