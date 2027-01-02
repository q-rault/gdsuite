extends Node
## Each constant is accepted, or not a constant expression.

const Other = preload("other.gd")
const VECTOR = Vector2(1, 2)
const DATA = {"a": {"b": VECTOR}}

const A = PackedInt32Array([1])
const B = [PackedInt32Array()]
const C = str(1)
const D = [str(1)]
const E = DATA.a.b.x
const F = DATA.a.c
const G = Other.LIST[1].y
const H = Other.DATA.b
const I = Other.make
const J = Other.shared
const K = Other.make()
const L = ConstantsOther
const M = ConstantsOther.DATA
const N = Node
const O = absf
const P = Node.PROCESS_MODE_ALWAYS
const Q = [Other.new]
const R = VECTOR.length()
const S = -VECTOR.x
const T = VECTOR as Vector2i
const U = VECTOR is Vector2
const V: int = VECTOR.x
const W: String = VECTOR.x
const X = Other as GDScript
const Y = Vector2([1][0], 1)
const Z = not []

enum Small { ONE = VECTOR.x }
enum Whole { ONE = Vector2i(1, 2).x, TWO = len("ab") }
enum Wrong { ONE = str(1) }

@export_range(0, VECTOR.x) var range_of_constant := 1.0
@export_range(0, str(1)) var range_of_call := 1.0
@export_enum("a", "b" + "c") var choice: int
