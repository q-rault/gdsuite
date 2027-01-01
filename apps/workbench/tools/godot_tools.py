"""Follows the tools of Godot's editor: which ones there are, which ones
Workbench has, and what a new Godot changes.

    godot_tools.py record --godot EDITOR [--source DIR]
        Lists the tools of the Godot in godot-tools.toml and keeps the list in
        godot/<version>.json. EDITOR is the Godot program.

    godot_tools.py check
        Fails when a tool of that list is in no entry of godot-tools.toml, when
        an entry cites a tool or a test that does not exist, when host/src/actions.toml
        does not agree with it, or when docs/couverture.md is not the page that
        `page` writes. Needs no Godot.

    godot_tools.py page
        Writes docs/couverture.md.

    godot_tools.py compare --godot EDITOR [--base EDITOR] [--tag TAG] [--report FILE]
        Compares with another Godot, the latest stable by default. Stops with
        code 3 when a tool, a shortcut or a default setting changed, or when a source file of
        a tool that Workbench has did. With --base, the Godot of
        godot-tools.toml lists its tools again: do it on another system than the
        one of `record`, because some names and settings change with it.

    godot_tools.py latest
        Prints the tag of the latest stable Godot.

The list has two sources. The editor itself runs without a window and says what
it shows: see godot_inventory/. Its code gives the special editors and the
shortcuts, with names that do not change with the language.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from collections import Counter
from pathlib import Path

import features

TOOLS = Path(__file__).resolve().parent
EDITOR = TOOLS.parent
ROOT = EDITOR
CLASSES = EDITOR / "godot-tools.toml"
PAGE = ROOT / "docs/couverture.md"
GODOT_URL = "https://github.com/godotengine/godot.git"
STATES = {"done": "Fait", "partial": "Partiel", "missing": "Absent", "declined": "Écarté"}
SIGNS = {"done": "✅", "partial": "🟡", "missing": "⬜", "declined": "➖"}


def git(folder, *args):
    return subprocess.run(["git", "-C", str(folder), *args], check=True, capture_output=True, text=True).stdout


def series(tag):
    """`4.8.1-stable` -> `4.8`, as Godot names its settings file."""
    return ".".join(tag.removesuffix("-stable").split(".")[:2])


def latest_stable():
    out = subprocess.run(["git", "ls-remote", "--tags", "--refs", GODOT_URL, "*-stable"], check=True, capture_output=True, text=True).stdout
    tags = [line.rsplit("/", 1)[1] for line in out.splitlines()]
    return max((tag for tag in tags if re.fullmatch(r"\d+(\.\d+)+-stable", tag)), key=lambda tag: [int(part) for part in tag.removesuffix("-stable").split(".")])


def source_of(tag, folder):
    """The code of the editor at a tag, in a clone that holds nothing else."""
    if not (folder / ".git").exists():
        folder.mkdir(parents=True, exist_ok=True)
        git(folder, "init", "-q")
        git(folder, "remote", "add", "origin", GODOT_URL)
        git(folder, "config", "remote.origin.promisor", "true")
        git(folder, "config", "remote.origin.partialclonefilter", "blob:none")
    git(folder, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", f"refs/tags/{tag}:refs/tags/{tag}")
    git(folder, "sparse-checkout", "set", "editor", "modules")
    git(folder, "checkout", "-q", "-f", tag)
    return folder


# What the code says.

def quoted(text):
    return re.sub(r"\\(.)", r"\1", text)


def arguments(text, start):
    """The end of a call, up to its closing bracket."""
    depth, end, inside = 1, start, False
    while depth:
        sign = text[end]
        if inside:
            end += sign == "\\"
            inside = sign != '"'
        else:
            inside = sign == '"'
            depth += (sign in "({") - (sign in ")}")
        end += 1
    return text[start:end - 1]


def read_source(folder):
    plugins, shortcuts = {}, {}
    files = [path for top in ("editor", "modules") for path in sorted((folder / top).rglob("*.cpp"))]
    for path in files:
        name = path.relative_to(folder).as_posix()
        if "/tests/" in name:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for match in re.finditer(r"add_by_type<(\w+)>|add_editor_plugin\(memnew\((\w+)", text):
            plugins.setdefault(match[1] or match[2], [])
        # ED_SHORTCUT("id", TTRC("Name"), keys): the keys end with the call.
        for match in re.finditer(r'\bED_SHORTCUT(\w*)\("([^"]+)",', text):
            kind, id, rest = match[1], match[2], " ".join(arguments(text, match.end()).split())
            entry = shortcuts.setdefault(id, {"name": "", "keys": "", "mac": "", "file": name})
            if "OVERRIDE" in kind:
                system, _, keys = rest.partition(",")
                if "macos" in system:
                    entry["mac"] = keys.strip()
                continue
            title = re.match(r'(?:TTRC?|TTRGET)\("((?:[^"\\]|\\.)*)"(?:, *"[^"]*")?\)|"((?:[^"\\]|\\.)*)"', rest)
            entry["name"] = quoted(title[1] or title[2] or "") if title else ""
            entry["keys"] = rest[title.end():].strip(", ") if title else rest
            entry["file"] = name
    homes = {}
    for path in (path for top in ("editor", "modules") for path in sorted((folder / top).rglob("*.h"))):
        for name in re.findall(r"^class (\w+) (?:final )?:", path.read_text(encoding="utf-8", errors="replace"), re.M):
            code = path.with_suffix(".cpp")
            homes.setdefault(name, (code if code.exists() else path).relative_to(folder).as_posix())
    return {
        "plugins": {name: homes.get(name, "") for name in sorted(plugins)},
        "shortcuts": dict(sorted(shortcuts.items())),
    }


# What the editor shows.

def tidy(label):
    """A name without what depends on the computer. None when nothing is left."""
    label = label.replace("Command+", "Ctrl+").replace("Option+", "Alt+").replace("⌘", "Ctrl+").replace("⌥", "Alt+")
    parts = [part.strip() for part in label.split(" > ")]
    # Numbers are states: a zoom, a line, a layer.
    if any(part and not re.search(r"[^\W\d_]", part) for part in parts):
        return None
    label = " > ".join(part for part in parts if part)
    return label or None


def read_editor(program, tag):
    """Runs the inventory in a home of its own. A class that makes the editor
    crash is skipped, and written in the list."""
    skipped = []
    with tempfile.TemporaryDirectory(prefix="godot-tools-") as folder:
        folder = Path(folder).resolve()
        for settings in ("Library/Application Support/Godot", ".config/godot"):
            (folder / settings).mkdir(parents=True)
            (folder / settings / f"editor_settings-{series(tag)}.tres").write_text(
                '[gd_resource type="EditorSettings" format=3]\n\n[resource]\ninterface/editor/localization/editor_language = "en"\n')
        out = folder / "inventory.json"
        while not out.exists():
            shutil.rmtree(folder / "project", ignore_errors=True)
            shutil.copytree(TOOLS / "godot_inventory", folder / "project", ignore=shutil.ignore_patterns(".godot"))
            env = {key: value for key, value in os.environ.items() if not key.startswith("XDG_")}
            env |= {"HOME": str(folder), "INVENTORY": str(out), "INVENTORY_SKIP": ",".join(skipped)}
            run = subprocess.run([program, "--headless", "--editor", "--path", str(folder / "project")], env=env, capture_output=True, text=True, errors="replace", timeout=300)
            if out.exists():
                break
            note = Path(f"{out}.now")
            culprit = note.read_text() if note.exists() else ""
            if not culprit or culprit in skipped or len(skipped) == 12:
                sys.exit(f"Godot stopped before the list was written (code {run.returncode}).\n{run.stderr[-3000:]}")
            print(f"skipped {culprit}: the editor stops on it", file=sys.stderr)
            skipped.append(culprit)
        text = out.read_text().replace(str(folder), "~")
    data = json.loads(text)
    names = lambda labels: sorted({label for label in map(tidy, labels) if label})
    return {
        "docks": {dock: names(labels) for dock, labels in sorted(data["docks"].items())},
        "menus": names(data["menus"]),
        "classes": {name: kept for name, labels in sorted(data["classes"].items()) if (kept := names(labels))},
        "settings": {name: value for name, value in sorted(data["settings"].items()) if not name.startswith("export/")},
        "skipped": skipped,
    }


def record(program, tag, source):
    version = subprocess.run([program, "--version"], capture_output=True, text=True).stdout.strip()
    if not version.startswith(tag.replace("-stable", ".stable")):
        sys.exit(f"{program} is Godot {version}, not {tag}")
    return {"godot": tag, **read_editor(program, tag), **read_source(source)}


def items(data):
    """Every tool of a list, as godot-tools.toml names them."""
    names = {f"menu:{name}" for name in data["menus"]}
    names |= {f"plugin:{name}" for name in data["plugins"]}
    names |= {f"shortcut:{name}" for name in data["shortcuts"]}
    names |= {f"dock:{dock} > {label}" for dock, labels in data["docks"].items() for label in labels}
    names |= {f"dock:{dock}" for dock in data["docks"]}
    return names


# What Workbench has.

def pattern(text):
    """`*` is the only sign: names have `[`, `?` and the like."""
    return re.compile(".*".join(map(re.escape, text.split("*"))))


def sort_items(names, tools):
    """Gives each item to the tool with the most precise pattern."""
    owners, errors, used = {}, [], set()
    patterns = [(len(text.replace("*", "")) + (0 if "*" in text else 10_000), text, tool, pattern(text)) for tool in tools for text in tool["godot"]]
    for name in sorted(names):
        found = [entry for entry in patterns if entry[3].fullmatch(name)]
        if not found:
            errors.append(f"à classer : {name}")
            continue
        best = max(entry[0] for entry in found)
        winners = {id(entry[2]): entry for entry in found if entry[0] == best}
        if len(winners) > 1:
            errors.append(f"classé deux fois : {name} ({', '.join(entry[2]['name'] for entry in winners.values())})")
        winner = next(iter(winners.values()))
        owners[name] = winner[2]
        used |= {(id(entry[2]), entry[1]) for entry in winners.values()}
    for _, text, tool, _ in patterns:
        if (id(tool), text) not in used:
            errors.append(f"ne désigne rien : {text} ({tool['name']})")
    for tool in tools:
        mine = [name for name, owner in owners.items() if owner is tool]
        for text in tool.get("without", []):
            if not any(pattern(text).fullmatch(name) for name in mine):
                errors.append(f"without ne désigne rien : {text} ({tool['name']})")
    return owners, errors


def we_have(name, tool):
    """Whether we have this tool of Godot."""
    if tool["state"] == "partial":
        return not any(pattern(text).fullmatch(name) for text in tool.get("without", []))
    return tool["state"] == "done"


def load():
    config = tomllib.loads(CLASSES.read_text(encoding="utf-8"))
    path = EDITOR / "godot" / f"{config['tag']}.json"
    return config, json.loads(path.read_text(encoding="utf-8")) if path.exists() else None, path


def known_commands():
    code = (EDITOR / "host/src/commands.rs").read_text(encoding="utf-8")
    body = re.search(r"pub enum Command \{(.*?)\n\}", code, re.S)[1]
    return set(re.findall(r"^    ([A-Z]\w*)", body, re.M))


def known_tests():
    usage = (EDITOR / "tests/platformer.sh").read_text(encoding="utf-8").splitlines()[1]
    units = set()
    for path in (EDITOR / "host/src").rglob("*.rs"):
        units |= {f"unit:{name}" for name in re.findall(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)", path.read_text(encoding="utf-8"))}
    return {"inspector", "features", "agent", *re.search(r"\[(.*)\]", usage)[1].split("|")} | units


def check_tools(tools):
    errors, tests = [], known_tests()
    for name, count in Counter(tool["name"] for tool in tools).items():
        if count > 1:
            errors.append(f"deux outils ont le nom {name}")
    for tool in tools:
        say = lambda text: errors.append(f"{tool['name']} : {text}")
        state = tool.get("state")
        if state not in STATES:
            say(f"état inconnu, {state}")
        if state in ("done", "partial") and not tool.get("tests"):
            say("aucun test ne le prouve")
        if state == "partial" and not tool.get("lacks"):
            say("dites ce qui manque (lacks)")
        if "without" in tool and state != "partial":
            say("without ne va qu’avec l’état partial")
        if state == "declined" and not tool.get("why"):
            say("dites pourquoi il est écarté (why)")
        for test in set(tool.get("tests", [])) - tests:
            say(f"le test {test} n’existe pas")
    return errors


def functions_of(actions, owners):
    """Gives the elements of Godot to the functions of actions.toml: function → its elements.
    Then the domain of each group: the one of its elements."""
    errors, found, taken, domains = [], {}, {}, {}
    for action in actions:
        say = lambda text: errors.append(f"actions.toml, {action.name} : {text}")
        mine = found.setdefault(action, [])
        for text in action.godot:
            names = [name for name in sorted(owners) if pattern(text).fullmatch(name)]
            if not names:
                say(f"ne désigne rien, {text}")
            for name in names:
                if domains.setdefault(action.group, owners[name]["domain"]) != owners[name]["domain"]:
                    say(f"{name} est du domaine {owners[name]['domain']}, et son groupe de {domains[action.group]}")
                if name in taken:
                    say(f"{name} est déjà dans « {taken[name]} »")
                taken[name] = action.name
                mine.append(name)
    return found, domains, errors


def check_actions(actions, owners, tests):
    """Each action exists, and in the domains of tests/features/, no element of Godot is forgotten."""
    functions, domains, errors = functions_of(actions, owners)
    commands, known = known_commands(), known_tests()
    for (group, name), count in Counter((action.group, action.name) for action in actions).items():
        if count > 1:
            errors.append(f"actions.toml : deux actions de {group} ont le nom {name}")
    for action, mine in functions.items():
        say = lambda text: errors.append(f"actions.toml, {action.name} : {text}")
        have = [name for name in mine if we_have(name, owners[name])]
        if action.group not in domains:
            say(f"rien ne dit de quel domaine est {action.group}")
        if action.command and action.command.split("(")[0] not in commands:
            say(f"la commande {action.command} n’existe pas")
        if bool(action.keys) != bool(action.mac) or action.keys and not action.command:
            say("un raccourci a une commande, et ses deux touches (keys, mac)")
        for test in set(action.tests) - known:
            say(f"le test {test} n’existe pas")
        if mine and not have and (action.command or action.drag or action.tests):
            say("godot-tools.toml dit que nous n’avons aucun de ses éléments")
    listed = {name for mine in functions.values() for name in mine}
    for domain in dict.fromkeys(test.domain for test in tests):
        errors += [f"actions.toml n’a aucune fonction pour {name}" for name, tool in owners.items()
            if tool["domain"] == domain and tool["state"] != "declined" and name not in listed]
    return errors


def sources_of(owners, data):
    """The files behind each tool: those it cites, and those of its items."""
    files = {}
    for name, tool in owners.items():
        kind, _, key = name.partition(":")
        file = {"plugin": data["plugins"].get(key), "shortcut": data["shortcuts"].get(key, {}).get("file")}.get(kind)
        mine = files.setdefault(tool["name"], set(tool.get("sources", [])))
        if file:
            mine.add(file)
    return files


def page(config, owners, tests, actions):
    tools = config["tool"]
    count = Counter(owner["name"] for owner in owners.values())
    ours = Counter(owner["name"] for name, owner in owners.items() if we_have(name, owner))
    asked = [tool for tool in tools if tool["state"] != "declined"]
    total, have = sum(count[tool["name"]] for tool in asked), ours.total()
    states = Counter(tool["state"] for tool in tools)
    lines = [
        f"# Couverture de Godot {config['tag'].removesuffix('-stable')}", "",
        "<!-- Page écrite par tools/godot_tools.py. Modifiez godot-tools.toml. -->", "",
        f"GDSuite Workbench a **{have} des {total} éléments** de l’éditeur de Godot, soit **{round(100 * have / total)} %**. "
        f"Ils sont rangés en {len(asked)} outils : {states['done']} faits, {states['partial']} partiels et {states['missing']} absents. "
        f"{sum(count[tool['name']] for tool in tools if tool['state'] == 'declined')} autres éléments sont écartés, avec une raison, et ne comptent pas.", "",
        "Un élément est un menu, un bouton, un raccourci, un panneau ou un éditeur spécialisé. La liste vient de Godot lui-même : son éditeur, lancé sans fenêtre, dit ce qu’il affiche, et son code donne les éditeurs spécialisés et les raccourcis. Le classement est dans [godot-tools.toml](../godot-tools.toml).", "",
        "Ce que ce chiffre ne dit pas :", "",
        "- Tous les éléments comptent pareil, un éditeur entier comme une case à cocher. Une fonction qui a un bouton et un raccourci compte deux fois ici, et une seule dans le compte par fonctions.",
        "- Un test prouve qu’un outil marche, pas que chaque détail est identique à Godot.",
        "- Le contenu des fenêtres de Godot, comme ses réglages, n’est pas compté élément par élément.",
        "- Ce que Workbench fait en plus n’est pas ici : voir [Différences avec Godot](differences.md).", "",
        "| Domaine | Éléments de Godot | Nous les avons | |", "| --- | ---: | ---: | ---: |",
    ]
    domains = list(dict.fromkeys(tool["domain"] for tool in tools))
    for domain in domains:
        mine = [tool["name"] for tool in asked if tool["domain"] == domain]
        whole, got = sum(count[name] for name in mine), sum(ours[name] for name in mine)
        if whole:
            lines.append(f"| {domain} | {whole} | {got} | {round(100 * got / whole)} % |")
    lines += functions_table(owners, tests, actions)
    for domain in domains:
        lines += ["", f"## {domain}", "", "| | Outil | Éléments | Ce qui manque, ou la raison | Tests |", "| :---: | --- | ---: | --- | --- |"]
        for tool in sorted((tool for tool in tools if tool["domain"] == domain), key=lambda tool: list(STATES).index(tool["state"])):
            tests = ", ".join("unitaire" if test.startswith("unit:") else f"`{test}`" for test in tool.get("tests", []))
            size = count[tool["name"]] if tool["state"] == "declined" else f"{ours[tool['name']]} / {count[tool['name']]}"
            lines.append(f"| {SIGNS[tool['state']]} | {tool['name']} | {size} | {tool.get('lacks') or tool.get('why') or ''} | {tests} |")
    lines += ["", " · ".join(f"{SIGNS[name]} {label}" for name, label in STATES.items()), ""]
    return "\n".join(lines)


PROOFS = {"same": "✅", "gap": "↔️", "ours": "☑️", "bare": "❔", "absent": "⬜"}


def functions_table(owners, tests, actions):
    """The functions of the domains that have a file in tests/features/: each counts once,
    whatever the number of its menus, buttons and shortcuts."""
    proofs, (functions, domains, _) = features.proofs(tests), functions_of(actions, owners)

    def state(action):
        if action in proofs:
            return "gap" if proofs[action][1] else "same"
        if not any(we_have(name, owners[name]) for name in functions[action]):
            return "absent"
        return "ours" if action.tests else "bare"

    lines = ["", "## Compté en fonctions", "",
        "Une fonction est ce qu’une personne fait, comme « verrouiller », quel que soit le nombre de menus, de boutons et de raccourcis qui y mènent. "
        "La liste, en anglais, est dans [actions.toml](../host/src/actions.toml). Elle n’est complète, et vérifiée comme telle, que dans ces domaines. "
        "Un [test lisible](../tests/features/LISEZMOI.md) fait faire la même chose au vrai Godot et compare les deux scènes : le mode `features` échoue si le résultat n’est plus celui de ce tableau.", "",
        "| Domaine | Fonctions de Godot | ✅ Identiques | ↔️ Avec un écart | ☑️ Testées sans Godot | ❔ Sans test | ⬜ Absentes |", "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    details = []
    for domain in dict.fromkeys(test.domain for test in tests):
        # What Godot does not have counts nowhere: see differences.md.
        mine = [action for action in functions if domains.get(action.group) == domain and functions[action]]
        count = Counter(map(state, mine))
        lines.append(f"| {domain} | {len(mine)} | " + " | ".join(str(count[kind]) for kind in PROOFS) + " |")
        details += ["", f"### {domain}, fonction par fonction", "",
            "« Nos accès » sont ceux que le mode `features` essaie un par un, avec le même résultat. Les autres accès de Godot sont comptés plus bas, par éléments.", "",
            "| | Fonction | Nos accès, vérifiés | Preuve, ou écart |", "| :---: | --- | --- | --- |"]
        for action in sorted(mine, key=lambda action: list(PROOFS).index(state(action))):
            kind = state(action)
            ways = []
            if kind in ("same", "gap"):
                ways = [name for name, there in (("souris", action.drag), ("commande", action.command), ("raccourci", action.keys), ("clic droit", "menu" in action.by), ("bouton", "button" in action.by)) if there]
            if action.asks == "file":
                ways = ["commande"]
            test, differs = proofs.get(action, ("", ""))
            proof = f"{test} : {differs}" if differs else test or ", ".join(f"`{name}`" for name in action.tests if kind == "ours")
            details.append(f"| {PROOFS[kind]} | {action.name} | {', '.join(ways)} | {proof} |")
    return lines + details


# What changes with another Godot.

def differences(old, new, owners, changed_files):
    tools = {id(tool): tool for tool in owners.values()}.values()
    report = []

    def section(title, lines):
        if lines:
            report.extend([f"## {title} ({len(lines)})", "", *lines, ""])

    def owner(name):
        # With --base, a name of this system can be in no entry.
        return f"{owners[name]['name']}, {STATES[owners[name]['state']].lower()}" if name in owners else "à classer"

    before, after = items(old), items(new)
    section("Outils ajoutés, à classer", [f"- `{name}`" for name in sorted(after - before)])
    section("Outils retirés ou renommés", [f"- `{name}` · {owner(name)}" for name in sorted(before - after)])
    keys = lambda entry: entry["mac"] or entry["keys"] or "aucune touche"
    section("Raccourcis modifiés", [
        f"- `{name}` : `{keys(old['shortcuts'][name])}` → `{keys(new['shortcuts'][name])}` · {owner('shortcut:' + name)}"
        for name in sorted(old["shortcuts"].keys() & new["shortcuts"].keys())
        if keys(old["shortcuts"][name]) != keys(new["shortcuts"][name])])
    kinds = []
    for name in sorted(old["classes"].keys() | new["classes"].keys()):
        was, now = set(old["classes"].get(name, [])), set(new["classes"].get(name, []))
        changes = [f"+ {label}" for label in sorted(now - was)] + [f"− {label}" for label in sorted(was - now)]
        if changes:
            kinds.append(f"- `{name}` : " + ", ".join(changes))
    section("Outils qui viennent avec un type de nœud ou de ressource", kinds)
    section("Réglages par défaut modifiés", [
        f"- `{name}` : `{old['settings'].get(name, 'absent')}` → `{new['settings'].get(name, 'absent')}`"
        for name in sorted(old["settings"].keys() | new["settings"].keys())
        if old["settings"].get(name) != new["settings"].get(name)])
    sources = sources_of(owners, old)
    touched = []
    for tool in tools:
        files = sorted(sources[tool["name"]] & changed_files.keys())
        if files and tool["state"] in ("done", "partial"):
            touched.append(f"- **{tool['name']}** : " + ", ".join(f"[`{file}`]({changed_files[file]})" for file in files))
    section("Outils que nous avons, dont le code a changé", touched)
    return "\n".join(report)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["record", "check", "page", "compare", "latest"])
    parser.add_argument("--godot", help="the Godot program")
    parser.add_argument("--base", help="for compare: the Godot program of godot-tools.toml")
    parser.add_argument("--source", type=Path, default=EDITOR / ".build/godot-source", help="where the code of Godot is kept")
    parser.add_argument("--tag", help="for compare: the other Godot")
    parser.add_argument("--report", type=Path, help="for compare: where to write the changes")
    args = parser.parse_args()
    if args.command == "latest":
        print(latest_stable())
        return
    config, data, path = load()
    if args.command == "record":
        data = record(args.godot, config["tag"], source_of(config["tag"], args.source))
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps(data, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
        print(f"{len(items(data))} tools in {path.relative_to(ROOT)}")
        return
    if data is None:
        sys.exit(f"{path} is missing: run record")
    tools = config.get("tool", [])
    owners, errors = sort_items(items(data), tools)
    errors += check_tools(tools)
    tests, actions = features.all_features(), features.actions()
    errors += check_actions(actions, owners, tests)
    if args.command == "compare":
        if errors:
            sys.exit("run check first: " + errors[0])
        tag = args.tag or latest_stable()
        if tag == config["tag"]:
            print(f"Godot {tag} is still the one followed")
            return
        old_source = source_of(config["tag"], args.source)
        if args.base:
            data = record(args.base, config["tag"], old_source)
            owners, _ = sort_items(items(data), tools)
        new = record(args.godot, tag, source_of(tag, args.source))
        names = git(args.source, "diff", "--name-only", config["tag"], tag, "--", "editor", "modules").splitlines()
        link = f"https://github.com/godotengine/godot/commits/{tag}/"
        report = differences(data, new, owners, {name: link + name for name in names})
        text = f"# De Godot {config['tag']} à {tag}\n\n" + (report or "Rien n’a changé pour nous.\n")
        if args.report:
            args.report.write_text(text, encoding="utf-8")
        print(text)
        sys.exit(3 if report else 0)
    if not errors:
        text = page(config, owners, tests, actions)
        if args.command == "page":
            PAGE.write_text(text, encoding="utf-8", newline="\n")
        elif not PAGE.exists() or PAGE.read_text(encoding="utf-8") != text:
            errors.append("docs/couverture.md n’est pas à jour : godot_tools.py page")
    if errors:
        print("\n".join(errors))
        sys.exit(f"godot FAILED: {len(errors)} à corriger")
    states = Counter(tool["state"] for tool in tools)
    print(f"godot ok: {sum(we_have(name, tool) for name, tool in owners.items())} of {sum(tool['state'] != 'declined' for tool in owners.values())} items of Godot, {len(tools)} tools, " + ", ".join(f"{states[name]} {name}" for name in STATES))


if __name__ == "__main__":
    main()
