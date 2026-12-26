"""Makes a copy of the preview answer selections late, for the `late` mode.

    late_answers.py ENGINE.GD

The messages stay in order, as on a loaded computer: what follows a late answer
waits for it. Only the copy the test opens has this delay.
"""
from pathlib import Path
import sys

DELAY_MS = 300
SEND = "\tbridge.send_message(text)\n"
LATE = f'''\tvar due := Time.get_ticks_msec() + ({DELAY_MS} if message.kind == "selection" else 0)
\tif not late_answers.is_empty():
\t\tdue = maxi(due, late_answers.back().due)
\tlate_answers.append({{"due": due, "text": text}})
\t_send_late_answers()

var late_answers: Array[Dictionary] = []

func _send_late_answers() -> void:
\twhile not late_answers.is_empty() and late_answers[0].due <= Time.get_ticks_msec():
\t\tbridge.send_message(late_answers.pop_front().text)
'''
FRAME = "func _process(delta: float) -> void:\n"

if __name__ == "__main__":
    engine = Path(sys.argv[1])
    text = engine.read_text()
    for line in SEND, FRAME:
        if text.count(line) != 1:
            sys.exit(f"{engine}: expected once: {line!r}")
    engine.write_text(text.replace(SEND, LATE).replace(FRAME, FRAME + "\t_send_late_answers()\n"))
