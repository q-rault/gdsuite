"""Writes host/src/node_docs.json: what each class of node is for, in French
when Godot's own translation has it.

Usage: node_docs.py /path/to/godot-source
The source needs doc/classes, modules/*/doc_classes and doc/translations/fr.po.
Godot's documentation has the licence of the engine (MIT): see LICENSE.txt.
"""
import ast, json, re, sys
from pathlib import Path
from xml.etree import ElementTree

source = Path(sys.argv[1])
target = Path(__file__).parent.parent / "host/src/node_docs.json"


def translations(path):
    """The entries of a .po file, without the ones to review."""
    known, fields, field, fuzzy = {}, {"msgid": "", "msgstr": ""}, None, False
    for line in path.read_text(encoding="utf-8").splitlines() + [""]:
        if line.startswith(("msgid ", "msgstr ")):
            field, text = line.split(" ", 1)
            fields[field] = ast.literal_eval(text)
        elif line.startswith('"') and field:
            fields[field] += ast.literal_eval(line)
        elif line.startswith("#,"):
            fuzzy = "fuzzy" in line
        elif not line:
            if fields["msgid"] and fields["msgstr"] and not fuzzy:
                known[fields["msgid"]] = fields["msgstr"]
            fields, field, fuzzy = {"msgid": "", "msgstr": ""}, None, False
    return known


def plain(text):
    """Godot's marks, taken out: the panel shows plain text."""
    text = re.sub(r"\[csharp\].*?\[/csharp\]", "", text, flags=re.S)
    text = re.sub(r"\[/?(codeblocks?|gdscript|b|i|u|s|center|kbd|code)[^\]]*\]", "", text)
    text = re.sub(r"\[url=[^\]]*\](.*?)\[/url\]", r"\1", text, flags=re.S).replace("[br]", "\n")
    text = re.sub(r"\[method ([^\]]*)\]", r"\1()", text)
    text = re.sub(r"\[(?:member|signal|constant|enum|param|annotation|theme_item|constructor|operator) ([^\]]*)\]", r"\1", text)
    text = re.sub(r"\[(@?[A-Za-z0-9_]+)\]", r"\1", text)
    lines = [line.rstrip() for line in text.replace("\t", "    ").splitlines()]
    return re.sub(r"\n{2,}", "\n", "\n".join(lines)).strip()


def entry(element):
    """The text as the template of the translations has it."""
    lines = (element.text or "").strip("\n").splitlines()
    indents = [len(line) - len(line.lstrip("\t")) for line in lines if line.strip()]
    cut = min(indents, default=0)
    return "\n".join(line[cut:] for line in lines).strip()


french = translations(source / "doc/translations/fr.po")
files = [*source.glob("doc/classes/*.xml"), *source.glob("modules/*/doc_classes/*.xml")]
classes = {root.get("name"): root for root in (ElementTree.parse(file).getroot() for file in files)}


def is_node(name):
    while name in classes and name != "Node":
        name = classes[name].get("inherits")
    return name == "Node"


docs, translated = {}, 0
for name in sorted(filter(is_node, classes)):
    root = classes[name]
    texts = [entry(root.find(part)) for part in ("brief_description", "description")]
    said = [french.get(text, french.get(text.replace("\n", "\n\n"), "")) for text in texts]
    translated += bool(said[0])
    docs[name] = [plain(mine or text) for mine, text in zip(said, texts)]
    if root.get("deprecated") is not None:
        docs[name].append("deprecated")
    elif root.get("experimental") is not None:
        docs[name].append("experimental")
target.write_text(json.dumps(docs, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
print(len(docs), "classes,", translated, "in French,", target.stat().st_size, "bytes")
