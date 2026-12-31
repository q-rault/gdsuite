"""Makes data/engine-<version>.json, what gdanalyzer needs from Godot's
extension_api.json (godot --headless --dump-extension-api) and from ClassDB at
run time (scripts/class_db.gd says how to write class_db.json).

    python3 scripts/slim_api.py extension_api.json class_db.json data/engine-4.7.2.json

A class's "internal" members are those only ClassDB has. Their names start with
"_": scripts can use them, but the documentation leaves them out.
"unbound" names the methods that are neither virtual nor in what
`ClassDB::has_method` finds: `Object.free()`.

Methods are [return type, is_static, [argument types], default argument
count, is_vararg, is_virtual (classes) or is_const (built-in types),
[argument names]]. Utility functions are [return type, [argument types],
is_vararg, [argument names]].
"""
import json
import sys

api = json.load(open(sys.argv[1]))
class_db = json.load(open(sys.argv[2]))
out = {"version": "{major}.{minor}.{patch}".format(**api["header"]["version"]) if "version" in api["header"] else api["header"]["version_full_name"]}
out["operators"] = []
for b in api["builtin_classes"]:
    for op in b.get("operators", []):
        out["operators"].append([b["name"], op["name"], op.get("right_type", ""), op["return_type"]])


def args(m):
    return [a["type"] for a in m.get("arguments", [])]


def arg_names(m):
    return [a["name"] for a in m.get("arguments", [])]


def defaults(m):
    return sum(1 for a in m.get("arguments", []) if "default_value" in a)


out["classes"] = {}
for c in api["classes"]:
    runtime = class_db[c["name"]]
    methods = {}
    for m in c.get("methods", []):
        methods[m["name"]] = [m.get("return_value", {}).get("type", "void"), m.get("is_static", False), args(m), defaults(m), m.get("is_vararg", False), m.get("is_virtual", False), arg_names(m)]
    internal = {"methods": {}, "properties": {}, "signals": []}
    for name, method in runtime["methods"].items():
        if name not in methods:
            # `free` isn't internal, but isn't in the extension API either.
            (internal["methods"] if name.startswith("_") else methods)[name] = method
    returns = {name: m[0] for name, m in (methods | internal["methods"]).items()}
    properties = {}
    for p in c.get("properties", []):
        # The getter's return type: a property's own type can list several
        # resource classes ("BaseMaterial3D,ShaderMaterial").
        t = returns.get(p.get("getter", ""), p["type"].split(",")[0])
        properties[p["name"]] = [t, not p.get("setter")]
    signals = [s["name"] for s in c.get("signals", [])]
    for name, prop in runtime["properties"].items():
        # A name with a "/" is out of a script's reach.
        if name not in properties and name.isidentifier():
            internal["properties"][name] = prop
    internal["signals"] = sorted(s for s in runtime["signals"] if s not in signals)
    unbound = sorted(name for name, m in runtime["methods"].items() if not m[5] and name not in runtime["bound"])
    out["classes"][c["name"]] = {
        "inherits": c.get("inherits", ""),
        "instantiable": c.get("is_instantiable", False),
        "methods": methods,
        "properties": properties,
        "signals": signals,
        "constants": {k["name"]: k["value"] for k in c.get("constants", [])},
        "enums": {e["name"]: {v["name"]: v["value"] for v in e["values"]} for e in c.get("enums", [])},
    }
    # Left out when empty: most classes have none.
    internal = {k: v for k, v in internal.items() if v}
    if internal:
        out["classes"][c["name"]]["internal"] = internal
    if unbound:
        out["classes"][c["name"]]["unbound"] = unbound
out["builtins"] = {}
for b in api["builtin_classes"]:
    out["builtins"][b["name"]] = {
        "methods": {m["name"]: [m.get("return_type", "void"), m.get("is_static", False), args(m), defaults(m), m.get("is_vararg", False), m.get("is_const", False), arg_names(m)] for m in b.get("methods", [])},
        "members": {m["name"]: m["type"] for m in b.get("members", [])},
        "constants": {k["name"]: k["type"] for k in b.get("constants", [])},
        "enums": {e["name"]: {v["name"]: v["value"] for v in e["values"]} for e in b.get("enums", [])},
        "constructors": [args(c) for c in b.get("constructors", [])],
    }
out["singletons"] = [s["name"] for s in api["singletons"]]
out["global_constants"] = {c["name"]: c["value"] for c in api["global_constants"]}
out["global_enums"] = {}
for e in api["global_enums"]:
    out["global_enums"][e["name"]] = {v["name"]: v["value"] for v in e["values"]}
out["utility_functions"] = {f["name"]: [f.get("return_type", "void"), args(f), f.get("is_vararg", False), arg_names(f)] for f in api["utility_functions"]}
json.dump(out, open(sys.argv[3], "w"), separators=(",", ":"), sort_keys=True)
