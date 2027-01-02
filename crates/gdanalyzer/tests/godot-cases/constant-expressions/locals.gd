extends Node

const VECTOR = Vector2(1, 2)
const DATA = {"a": 1}
enum Kind { PLAIN }


func constants(parameter: int) -> void:
	const A = VECTOR
	const B = [A, {"c": A}]
	const C = B[1].c.x
	const D = B[0].length()
	const E = parameter
	const F = [parameter]
	const G = DATA.missing
	const H = Kind
	const I = H.PLAIN
	const J = A.x + I
	print(A, B, C, D, E, F, G, H, I, J)


func patterns(value: Variant) -> void:
	match value:
		VECTOR:
			print(1)
		DATA.a:
			print(2)
		Vector2(1, 2):
			print(3)
		DATA["a"]:
			print(4)
		VECTOR.x:
			print(5)
		-VECTOR.x:
			print(6)
		absf(-1.0):
			print(7)
		Kind.PLAIN:
			print(8)


func wrong_call_pattern(value: Variant) -> void:
	match value:
		str(1):
			print(1)


func wrong_method_pattern(value: Variant) -> void:
	match value:
		VECTOR.length():
			print(1)
