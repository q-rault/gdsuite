"""One short script per GDScript construct, for coverage.py to run in both engines."""


def ready(body, before=""):
    lines = "".join(f"\t{line}\n" for line in body.strip("\n").split("\n"))
    return f"extends Node2D\n\n{before}\nfunc _ready():\n{lines}"


LANGUAGE = [
    ("Values", "Local variables", ready("var a = 2\na = a + 3\nprint(a)")),
    ("Values", "Typed variables", ready("var a: int = 2\nprint(a)")),
    ("Values", "Integer arithmetic", ready("print(7 + 2, ' ', 7 - 2, ' ', 7 * 2, ' ', 7 / 2, ' ', 7 % 2)")),
    ("Values", "Float arithmetic", ready("print(1.5 + 2.25, ' ', 1.5 * 3.0, ' ', 1.0 / 4.0)")),
    ("Values", "Comparisons and boolean operators", ready("print(1 <= 2 and not 3 >= 4 or false)")),
    ("Values", "Compound assignment", ready("var a = 2\na *= 5\nprint(a)")),
    ("Values", "Ternary expressions", ready("var a = 2\nprint('big' if a > 1 else 'small')")),
    ("Values", "String formatting", ready("print('%s has %d' % ['Ann', 3])")),
    ("Values", "Arrays", ready("var a = [1, 2]\na.append(3)\nprint(a, ' ', a.size())")),
    ("Values", "Dictionaries", ready("var d = {'a': 1}\nd['b'] = 2\nprint(d)")),
    ("Values", "Vector math", ready("print(Vector2(1, 2) * 2 + Vector2(0.5, 0))")),
    ("Control flow", "if, elif and else", ready("var a = 2\nif a == 1:\n\tprint('one')\nelif a == 2:\n\tprint('two')\nelse:\n\tprint('more')")),
    ("Control flow", "for loops", ready("for i in 3:\n\tprint(i)")),
    ("Control flow", "while, break and continue", ready("var i = 0\nwhile true:\n\ti = i + 1\n\tif i == 2:\n\t\tcontinue\n\tif i > 3:\n\t\tbreak\n\tprint(i)")),
    ("Control flow", "match", ready("match 2:\n\t1:\n\t\tprint('one')\n\t_:\n\t\tprint('other')")),
    ("Functions", "Parameters and return values", ready("print(add(1, 2))", "func add(a, b):\n\treturn a + b\n")),
    ("Functions", "Default arguments", ready("print(add(1))", "func add(a, b = 4):\n\treturn a + b\n")),
    ("Functions", "Static functions", ready("print(twice(4))", "static func twice(a):\n\treturn a * 2\n")),
    ("Functions", "Lambdas", ready("var f = func(a): return a + 1\nprint(f.call(2))")),
    ("Functions", "await", ready("await get_tree().process_frame\nprint('next frame')")),
    ("Classes", "Script variables", ready("print(score)", "var score = 3\n")),
    ("Classes", "Constants", ready("print(LIMIT)", "const LIMIT = 9\n")),
    ("Classes", "Enums", ready("print(Kind.B)", "enum Kind { A, B }\n")),
    ("Classes", "Property setters and getters", ready("score = 3\nprint(score)", "var score = 0:\n\tset(value):\n\t\tscore = value * 2\n")),
    ("Classes", "Inner classes", ready("print(Item.new().price)", "class Item:\n\tvar price = 5\n")),
    ("Classes", "class_name", "class_name Probe\n" + ready("print('named')")),
    ("Classes", "Type checks and casts", ready("var n = self as Node2D\nprint(n is Node2D)")),
    ("Classes", "@export and @onready", ready("print(speed, ' ', label)", "@export var speed = 4\n@onready var label = name\n")),
    ("Nodes", "Signals", ready("hit.connect(on_hit)\nhit.emit()", "signal hit\n\nfunc on_hit():\n\tprint('hit')\n")),
    ("Nodes", "Signals with parameters", ready("hit.connect(on_hit)\nhit.emit(3)", "signal hit(damage)\n\nfunc on_hit(damage):\n\tprint(damage)\n")),
    ("Nodes", "Deferred calls", ready("call_deferred('later')\nprint('now')", "func later():\n\tprint('later')\n")),
    ("Nodes", "Creating nodes from a script", ready("var child = Node2D.new()\nadd_child(child)\nprint(get_child_count())")),
    ("Nodes", "_process", "extends Node2D\n\nvar done = false\n\nfunc _process(_delta):\n\tif not done:\n\t\tdone = true\n\t\tprint('frame')\n"),
]
