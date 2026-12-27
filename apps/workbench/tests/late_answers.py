"""Makes a copy of the preview answer selections late, for the `late` mode.

    late_answers.py ENGINE.GD

It can also lose the answer to a click in the view, answer a reload later still, and
tells where a 2D node is.

The messages stay in order, as on a loaded computer: what follows a late answer
waits for it. Only the copy the test opens has this delay.
"""
from pathlib import Path
import sys

DELAY_MS = 300
SEND = "\tbridge.send_message(text)\n"
LATE = f'''\tif losing and message.kind in ["selection", "selection_end", "canvas_end"]:
\t\tlosing = message.kind == "selection"
\t\treturn
\tvar due := Time.get_ticks_msec() + ({DELAY_MS} if message.kind == "selection" else reload_delay if message.kind == "reloaded" else 0)
\tif not late_answers.is_empty():
\t\tdue = maxi(due, late_answers.back().due)
\tlate_answers.append({{"due": due, "text": text}})
\t_send_late_answers()

var losing := false
var reload_delay := 0
var late_answers: Array[Dictionary] = []

func _send_late_answers() -> void:
\twhile not late_answers.is_empty() and late_answers[0].due <= Time.get_ticks_msec():
\t\tbridge.send_message(late_answers.pop_front().text)
'''
PING = '\t\t\t"ping":\n'
LOSE = '\t\t\t"lose_answer":\n\t\t\t\tlosing = true\n\t\t\t"late_reload":\n\t\t\t\treload_delay = int(tail)\n'
PROBE = "func _probe_selection(path: String) -> void:\n"
PROBE_2D = PROBE + '''\tif world is CanvasItem:
\t\tvar item: CanvasItem = world.get_node(path)
\t\tvar at := item.get_global_transform_with_canvas().origin
\t\tif canvas.pick(at) != path:
\t\t\t_error("%s is not at %s but %s" % [path, at, canvas.pick(at)])
\t\telse:
\t\t\t_report({"kind": "selection_probe", "point": [at.x, at.y], "size": [full_size.x, full_size.y]})
\t\treturn
'''
FRAME = "func _process(delta: float) -> void:\n"

if __name__ == "__main__":
    engine = Path(sys.argv[1])
    text = engine.read_text()
    for line in SEND, FRAME, PING, PROBE:
        if text.count(line) != 1:
            sys.exit(f"{engine}: expected once: {line!r}")
    text = text.replace(PING, LOSE + PING).replace(PROBE, PROBE_2D)
    engine.write_text(text.replace(SEND, LATE).replace(FRAME, FRAME + "\t_send_late_answers()\n"))
