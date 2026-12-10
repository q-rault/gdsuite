"""Writes the godot-versions action's outputs from godot-versions.json."""

import json
import os


def series_key(series: str) -> tuple[int, ...]:
    return tuple(int(part) for part in series.split("."))


def main() -> None:
    with open(os.environ["VERSIONS"], encoding="utf-8") as file:
        data = json.load(file)
    by_series = sorted(data["supported"].items(), key=lambda kv: series_key(kv[0]), reverse=True)
    supported = [release for _, release in by_series]
    latest = supported[0]
    every = json.loads(os.environ["EVERY"])
    latest_on = json.loads(os.environ["LATEST_ON"])
    include = [{"os": os_, "godot": release} for release in supported for os_ in every]
    include += [{"os": os_, "godot": latest} for os_ in latest_on if os_ not in every]
    if os.environ.get("DEPRECATED") == "true" and every:
        include += [{"os": every[0], "godot": release, "deprecated": True} for release in data.get("deprecated", {}).values()]
    print(f"matrix={json.dumps({'include': include})}")
    print(f"supported={json.dumps(supported)}")
    print(f"latest={latest}")


if __name__ == "__main__":
    main()
