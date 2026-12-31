"""An editor with its real window, on the hidden desktop, used by the CLI and by messages of
Windows in turn: undo both ways, then actions during a drag, a dialog and an open field."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from session import EDITOR, Refused, Session

s = Session(os.environ["WORKBENCH_PLATFORMER"], WORKBENCH_SESSION_WINDOW="1")
print(f"open {s.opening:.1f}s")
found = subprocess.run(["powershell.exe", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"name='gdsuite-workbench.exe'\" | % { \"$($_.ProcessId) $($_.CommandLine)\" }"],
                       capture_output=True, text=True).stdout.splitlines()
pid = next(line.split()[0] for line in found if s.name in line)


def cli(*words):
    began = time.time()
    try:
        answer = s.do(*words)
    except Refused as refused:
        answer = refused.args[0]
    kept = {key: answer[key] for key in ("error", "changed", "selection", "dirty", "undo", "redo", "busy", "drag", "dialog", "status", "elements") if key in answer}
    print(f"  cli {' '.join(words)[:70]} [{time.time() - began:.2f}s]", json.dumps(kept, ensure_ascii=False)[:420])
    return answer


def win(*words):
    subprocess.run([sys.executable, EDITOR / "spike/hidden_input.py", pid, *map(str, words)], check=True)
    time.sleep(0.25)



try:
    print("1. an edit of the interface, undone by the CLI")
    win("click", 268, 201)
    cli("peek")
    cli("run", "Undo")
    print("2. an edit of the CLI, undone and done again by Ctrl+Z in the window")
    cli("node", "set", "Reflection1", "max_distance", "12")
    win("key", "0x5A", "ctrl")
    cli("peek")
    print("3. during a drag in the tree")
    row, onto = (100, 224), (100, 247)
    win("down", *row)
    win("move", row[0] + 8, row[1] + 8)
    win("move", *onto)
    cli("peek")
    cli("node", "set", "Reflection3", "max_distance", "13")
    cli("node", "create", "Node3D", ".", "Pendant")
    cli("peek")
    win("up", *onto)
    time.sleep(0.6)
    cli("peek")
    for _ in range(4):
        if not cli("run", "Undo")["undo"]:
            break
    print("4. during a drag of the gizmo")
    cli("node", "create", "Node3D", ".", "Prise")
    cli("node", "set", "Prise", "position", "[3,1,2]")
    win("down", 602, 170)
    win("move", 625, 172)
    win("move", 660, 176)
    cli("peek")
    cli("node", "set", "Reflection3", "max_distance", "14")
    cli("run", "Undo")
    win("up", 660, 176)
    time.sleep(0.6)
    cli("peek")
    print("5. under the dialog that creates a node")
    win("click", 22, 92)
    cli("peek")
    cli("node", "create", "Node3D", ".", "Dessous")
    cli("run", "Undo")
    cli("key", "escape")
    print("6. while a field of the inspector is typed in")
    cli("select", "Prise")
    win("click", 1010, 248)
    win("key", "0x37")
    cli("peek")
    cli("node", "set", "Reflection3", "max_distance", "15")
    cli("shot", str(Path(os.environ["SPIKE_WORK"]) / "window.png"))
    win("key", "0x0D")
    cli("peek")
finally:
    s.close()
