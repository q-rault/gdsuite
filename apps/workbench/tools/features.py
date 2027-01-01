"""Reads host/src/actions.toml, the list of our actions, and the files of tests/features/,
whose tables say what each action must give next to the real Godot. tests/features.py
proves them, and godot_tools.py counts what they prove."""
import json
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

EDITOR = Path(__file__).resolve().parent.parent
FOLDER = EDITOR / "tests/features"
REGISTRY = EDITOR / "host/src/actions.toml"
SAME, GAP, REFUSED = "identique", "écart", "refusé"
HEAD = "| Test | Gestes | Face à Godot |"


@dataclass(frozen=True)
class Action:
    """A line of actions.toml, which explains each field."""
    name: str
    group: str
    godot: tuple
    command: str = ""
    keys: str = ""
    mac: str = ""
    by: tuple = ()
    tests: tuple = ()
    drag: str = ""
    verb: str = ""
    asks: str = ""
    quiet: bool = False
    replay: str = ""
    action: str = ""
    # (argument, where the gesture takes it), for each one.
    args: tuple = ()


def actions(path=REGISTRY):
    fixed = lambda value: tuple(value.items()) if isinstance(value, dict) else tuple(value) if isinstance(value, list) else value
    lists = lambda line: {key: fixed(value) for key, value in line.items()}
    return [Action(group=group, **lists(line)) for group, lines in tomllib.loads(path.read_text(encoding="utf-8")).items() for line in lines]


@dataclass
class Step:
    words: list
    # The nodes that it selects first, or the two ends of a drag.
    nodes: list
    action: Action | None = None
    answer: str = ""

    def __str__(self):
        return " ".join(self.words)

    def as_action(self, selected):
        """The action with arguments that gives the same, when there is one."""
        # The menu of a node chooses it first.
        selected = self.nodes if self.words[0] == "menu" else selected
        if not self.action or not self.action.action or len(selected) != 1 and not self.action.drag and "selection" not in dict(self.action.args).values():
            return None
        given = {"answer": self.answer, "selection": list(selected), **dict(zip(["selected"], selected))}
        if self.action.drag:
            given |= dict(zip(["dragged", "onto"], self.nodes))
        if self.action.asks in ("value", "new", "resource", "slot"):
            name, _, value = self.answer.partition(" ")
            given |= {"property": name, "value": {
                "value": lambda: json.loads(f"[{value}]" if "," in value else value),
                "new": lambda: {"new": value},
                "resource": lambda: {"file": f"res://{value}"},
                "slot": lambda: None,
            }[self.action.asks]()}
        if self.action.asks == "pose":
            component, value = self.pose()
            # An angle alone is that of a 2D node.
            given[component] = value[0] if component == "rotation" and len(value) == 1 else value
            return {"action": self.action.action} | {name: given[source] for name, source in self.action.args if source in given}
        return {"action": self.action.action} | {name: given[source] for name, source in self.action.args if source}

    def pose(self):
        """What `place position 1,2,3` says: the component, and its numbers."""
        component, _, value = self.answer.partition(" ")
        return component, [float(number) for number in value.split(",")]


@dataclass
class Feature:
    name: str
    domain: str
    steps: list = field(default_factory=list)
    refused: bool = False
    # Why the real Godot does not give the same scene, when we know that it does not.
    differs: str = ""
    # Then, how the two scenes differ: `-` for Godot, `+` for us.
    gap: list = field(default_factory=list)

    def actions(self):
        return [step.action for step in self.steps if step.action]

    def gestures(self):
        """How long it takes: a person types `1,2,3` in three fields."""
        return sum(step.words[2].count(",") + 1 if step.words[0] in ("set", "place") else 1 for step in self.steps)


def read_step(text, known):
    """A step, or why it is none."""
    verb, *words = text.split()
    commands = {action.command: action for action in known if action.command}
    verbs = {action.verb: action for action in known if action.verb}
    if verb == "select" and words:
        return Step([verb, *words], words)
    if verb == "run" and len(words) == 1 and words[0] in commands:
        return Step([verb, *words], [], commands[words[0]])
    if verb == "menu" and len(words) == 2 and words[1] in commands:
        return Step([verb, *words], words[:1], commands[words[1]])
    if verb == "drag" and len(words) == 2:
        kind = "scene" if words[0].endswith(".tscn") else "node"
        return Step([verb, *words], words, next(action for action in known if action.drag == kind))
    if verb in verbs and len(words) == (2 if verbs[verb].asks in ("value", "pose", "new", "resource") else 1):
        return Step([verb, *words], [], verbs[verb], " ".join(words))
    raise ValueError(f"étape inconnue, {text}")


def read(path, known=None):
    """The tests of a domain: the lines of its table, then the gaps with Godot, one title for each."""
    known = known or actions()
    text = path.read_text(encoding="utf-8")
    domain = re.search(r"^# (.+)$", text, re.M)[1]
    _, _, table = text.partition(HEAD + "\n")
    rows = [line for line in table.partition("\n\n")[0].splitlines()[1:]]
    if not rows:
        raise ValueError(f"{path.name} : il faut un tableau « {HEAD} »")
    gaps = {name: gap.splitlines() for name, gap in re.findall(r"^### ([^\n]+)\n+```diff\n(.*?)^```$", text, re.M | re.S)}
    found = []
    for row in rows:
        cells = [cell.strip() for cell in row.strip().strip("|").split("|")]
        say = lambda problem: ValueError(f"{path.name}, « {cells[0]} » : {problem}")
        if len(cells) != 3:
            raise say("il faut trois colonnes")
        result = re.fullmatch(rf"{SAME}|({REFUSED})|(?:({REFUSED}), )?{GAP} : (.+)", cells[2])
        if not result:
            raise say(f"résultat inconnu, {cells[2]}")
        try:
            steps = [read_step(step, known) for step in re.findall(r"`([^`]+)`", cells[1])]
        except ValueError as problem:
            raise say(problem) from None
        if not steps or not steps[-1].action:
            raise say("la dernière étape doit être une action")
        for action in (step.action for step in steps if step.action):
            if not action.replay and not action.drag:
                raise say(f"actions.toml ne dit pas comment Godot refait « {action.name} » (replay)")
        one = Feature(cells[0], domain, steps, bool(result[1] or result[2]), result[3] or "", gaps.pop(cells[0], []))
        if one.differs and not one.gap or one.gap and not one.differs:
            raise say(f"un écart a sa raison dans le tableau, et son bloc diff sous « ### {one.name} »")
        if one.name in {other.name for other in found}:
            raise say("deux tests ont ce nom")
        found.append(one)
    if gaps:
        raise ValueError(f"{path.name} : aucun test ne s’appelle {', '.join(gaps)}")
    return found


def files():
    """The tests of each file, by its name."""
    known = actions()
    return {path.stem: read(path, known) for path in sorted(FOLDER.glob("*.md")) if path.name != "LISEZMOI.md"}


def all_features():
    return [feature for tests in files().values() for feature in tests]


# A mode of check.sh has a time limit: a file whose tests have more gestures than this gives one more mode.
MOST = 30
# The mode of tests/chains.py, which has proofs of its own.
CHAINS = "features-chains"


def parts(found=None):
    """The modes that share the tests → their tests. The longest go first, each to the
    mode of its file that has the fewest gestures."""
    shared = {}
    for name, tests in (files() if found is None else found).items():
        modes = [[] for _ in range(-(-sum(map(Feature.gestures, tests)) // MOST))]
        for test in sorted(tests, key=Feature.gestures, reverse=True):
            min(modes, key=lambda mode: sum(map(Feature.gestures, mode))).append(test)
        shared |= {f"features-{name}-{number}": mode for number, mode in enumerate(modes, 1)}
    return shared | {CHAINS: []}


# What a test says of the scenes, once Workbench and Godot are done.

NOTHING = "l’action est acceptée, mais elle ne change rien"


def judge(test, before, ours, theirs, answer, difference):
    """What is wrong with a test. `before` is the scene at the start, as Godot reads it, like `ours`
    and `theirs`. `answer` is what Godot said instead of doing it."""
    problems = []
    if not test.refused and ours == before:
        problems.append(NOTHING + (", ni ici ni dans Godot" if theirs == before else ""))
    if answer and not test.refused:
        problems.append(f"Godot n’a pas pu faire la même chose : {answer}")
    elif not test.differs and ours != theirs:
        problems.append(f"Godot ne donne pas la même scène (- Godot, + Workbench) :\n{difference(theirs, ours)}")
    elif test.differs and ours == theirs:
        problems.append("l’écart avec Godot a disparu : écrivez « identique » ou « refusé », et retirez son bloc diff")
    elif test.differs and (gap := difference(theirs, ours)) != "\n".join(test.gap):
        problems.append(f"l’écart avec Godot n’est plus celui du test (- Godot, + Workbench) :\n{gap}")
    return problems


def proofs(tests):
    """The functions that these tests compare with Godot → (the test, why Godot differs).
    A gap is the one of the last action, and it is what one must know of the function."""
    found = {}
    for test in tests:
        if test.differs:
            if not found.get(action := test.steps[-1].action, ("", ""))[1]:
                found[action] = (test.name, test.differs)
        elif not test.refused:
            for action in test.actions():
                found.setdefault(action, (test.name, ""))
    return found


if __name__ == "__main__":
    # For check.sh.
    print(*parts())
