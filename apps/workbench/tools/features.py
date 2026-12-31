"""Reads the files of tests/features/: each one describes the actions of a domain,
with the change that each of them must make. tests/features.py proves them, and
godot_tools.py counts what they prove."""
import re
from dataclasses import dataclass, field
from pathlib import Path

EDITOR = Path(__file__).resolve().parent.parent
FOLDER = EDITOR / "tests/features"
# The steps that stand for a command and what one types in the dialog it opens.
DIALOGS = {"create": "AddNode", "rename": "Rename", "change_type": "ChangeType", "save_branch": "SaveBranch"}
VERBS = {"select", "run", "menu", "drag", *DIALOGS}


@dataclass
class Feature:
    name: str
    domain: str
    steps: list = field(default_factory=list)
    change: list = field(default_factory=list)
    also: list = field(default_factory=list)
    refused: bool = False
    # Why the real Godot does not give the same scene, when we know that it does not.
    differs: str = ""

    def commands(self):
        """The commands of Workbench that the steps run."""
        return [DIALOGS.get(step[0]) or step[-1] for step in self.steps if step[0] in {"run", "menu", *DIALOGS}]


def read(path):
    text = path.read_text(encoding="utf-8")
    domain = re.search(r"^# (.+)$", text, re.M)[1]
    found = []
    for part in re.split(r"^## ", text, flags=re.M)[1:]:
        name, _, body = part.partition("\n")
        say = lambda problem: ValueError(f"{path.name}, « {name} » : {problem}")
        blocks = re.findall(r"^```(\w*)\n(.*?)^```$", body, re.M | re.S)
        if [kind for kind, _ in blocks] not in (["", "diff"], [""]):
            raise say("il faut un bloc d’étapes, puis un bloc diff ou « Refusé »")
        words = re.sub(r"^```.*?^```$", "", body, flags=re.M | re.S)
        one = Feature(name, domain, [line.split() for line in blocks[0][1].splitlines()])
        one.change = [line for line in blocks[1][1].splitlines()] if len(blocks) == 2 else []
        one.refused = bool(re.search(r"^Refusé", words, re.M))
        one.also = [item for line in re.findall(r"^Prouve aussi : (.+)$", words, re.M) for item in re.findall(r"`([^`]+)`", line)]
        differs = re.search(r"^Écart avec Godot : (.+)$", words, re.M)
        one.differs = differs[1] if differs else ""
        if one.refused == (len(blocks) == 2):
            raise say("il faut un bloc diff, ou « Refusé »")
        if one.refused and one.also:
            raise say("un refus ne prouve pas un élément de Godot")
        for step in one.steps:
            if step[0] not in VERBS or len(step) < 2:
                raise say(f"étape inconnue, {' '.join(step)}")
        found.append(one)
    return found


def all_features():
    return [feature for path in sorted(FOLDER.glob("*.md")) if path.name != "LISEZMOI.md" for feature in read(path)]


def shortcuts(mac):
    """The shortcuts of Godot that a unit test of commands.rs compares with ours:
    command → (name in Godot, key)."""
    code = (EDITOR / "host/src/commands.rs").read_text(encoding="utf-8")
    test = "the_godot_keymap_has_the_shortcuts_of_godot_on_macos" if mac else "outside_macos_the_keys_are_those_of_godot"
    body = code.split(f"fn {test}()", 1)[1].split("\n    }\n", 1)[0]
    return {command: (name, key) for name, key, command in re.findall(r'\("([^"]+)", "([^"]+)", Command::(\w+)\)', body)}


def proven(features):
    """The elements of Godot that the tests prove, as godot-tools.toml names them → the test."""
    names = {command: name for command, (name, _) in shortcuts(mac=False).items()}
    found = {}
    for feature in features:
        if feature.refused:
            continue
        for item in [f"shortcut:{names[command]}" for command in feature.commands() if command in names] + feature.also:
            found.setdefault(item, feature.name)
    return found
