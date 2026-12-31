"""Reads the transcripts of the trials: `bilan.py DIR ID…`. Calls and texts leave out the reading of the task and the final report."""
import json, sys, datetime
from pathlib import Path
at = lambda e: datetime.datetime.fromisoformat(e["timestamp"].replace("Z", "+00:00"))
for name in sys.argv[2:]:
    ev = [json.loads(l) for l in next(Path(sys.argv[1]).rglob(f"agent-{name}*.jsonl")).open(encoding="utf8")]
    ev = [e for e in ev if e.get("type") in ("user", "assistant")]
    calls = read = written = images = fails = 0; uses = {}; opening = tools = 0; log = []; models = set(); out = {}
    for e in ev:
        m = e["message"]
        if e["type"] == "assistant":
            models.add(m.get("model")); out[m.get("id")] = (m.get("usage") or {}).get("output_tokens", 0)
        for b in m["content"] if isinstance(m["content"], list) else []:
            if b["type"] == "tool_use":
                uses[b["id"]] = (b, at(e))
            elif b["type"] == "tool_result":
                u, began = uses[b["tool_use_id"]]; text = json.dumps(u["input"], ensure_ascii=False)
                if "consigne.txt" in text or u["name"] == "SubagentHandback": continue
                spent = (at(e) - began).total_seconds(); tools += spent
                body = b["content"] if isinstance(b["content"], list) else [{"type": "text", "text": b["content"] or ""}]
                got = sum(len(x.get("text", "")) for x in body if x["type"] == "text"); images += sum(x["type"] == "image" for x in body)
                calls += 1; read += got
                written += sum(len(v) for k, v in u["input"].items() if isinstance(v, str) and k != "description")
                bad = bool(b.get("is_error")); fails += bad
                if "wb.sh" in text and " open " in text: opening += spent
                log.append(f"   {spent:5.1f}s {'ERR ' if bad else ''}{u['name']} lu {got} : " + (u["input"].get("command") or u["input"].get("file_path") or text).replace("\n", " ⏎ ")[-700:])
    print(f"{name} {'/'.join(map(str, models))} {at(ev[0]):%H:%M:%S}-{at(ev[-1]):%H:%M:%S} total {(at(ev[-1])-at(ev[0])).total_seconds():.0f}s outils {tools:.0f}s (appel avec ouverture {opening:.1f}s) appels {calls} lu {read} écrit {written} images {images} erreurs {fails} jetons écrits {sum(out.values())}")
    print("\n".join(log))
