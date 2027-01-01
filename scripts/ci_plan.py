"""Decide what a CI run has to test. When in doubt, everything.

    ci_plan.py gdsuite    ci.yml: which of its jobs can the changes affect?
    ci_plan.py workbench  workbench.yml: on a pull request, can the changes affect the
                          end-to-end tests? On main, did the pull request test this already?
    ci_plan.py docs       docs.yml: which docs can the changes affect?
    ci_plan.py macos      workbench-macos.yml: did Workbench change since macOS last passed?
"""
import json
import os
import re
import subprocess
import sys

import nightly


def git(*args):
    return nightly.output("git", *args)


def api(path):
    return json.loads(nightly.output("gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def is_ancestor(sha):
    return subprocess.run(["git", "merge-base", "--is-ancestor", sha, "HEAD"], stderr=subprocess.DEVNULL).returncode == 0


def last_passed(workflow="ci.yml"):
    """The newest commit of main in our history that a workflow passed on.

    Not just the previous commit: if that one failed, a Workbench commit on top
    of it must not turn main green, since Nightly and Cut release trust that.
    """
    runs = api(f"actions/workflows/{workflow}/runs?branch=main&status=success&per_page=50")["workflow_runs"]
    # A fork's branch can be called main too.
    return next((run["head_sha"] for run in runs if run["event"] != "pull_request" and is_ancestor(run["head_sha"])), None)


def changes(base):
    """The files that differ from a commit, and whether each is gone. A renamed file is two."""
    fields = git("diff", "--name-status", "--no-renames", "-z", base, "HEAD").split("\0")
    return [(path, status == "D") for status, path in zip(fields[::2], fields[1::2])]


# The jobs of ci.yml that a change to a file can affect: the first line that matches.
# A file that no line knows affects them all.
#   lint     fmt, Clippy, versions, and in the package job, packaging and the addon
#   linux    the workspace's tests without gdcompile's, on Linux
#   windows  the same, on Windows
#   godot    gdcompile's and gdtest's tests, on every supported Godot
#   install  the install scripts
RUST = {"lint", "linux", "windows"}
JOBS = RUST | {"godot", "install"}
AREAS = [(re.compile(pattern), jobs) for pattern, jobs in [
    (r"\.github/workflows/ci\.yml$", JOBS),
    (r"\.github/actions/(setup-godot|godot-versions)/", {"godot"}),
    (r"\.github/actions/built-crates/|scripts/source_times\.py$", RUST | {"godot"}),
    # Engine has its own workspace and workflows: engine.yml and docs.yml.
    (r"(docs/content/)?engine/", set()),
    # Other workflows test these, or nothing does.
    (r"(\.github|apps|action|editors|examples|store|rfcs|crates/[^/]+/rfcs)/", set()),
    (r"(action\.yml|AGENTS\.md|MONOREPO\.md|RELEASING\.md)$", set()),
    (r"scripts/install\.(sh|ps1)$", {"install"}),
    # The scripts job always runs the scripts' own tests.
    (r"scripts/(addon_zip|publish_workspace|release)\.py$", {"lint"}),
    (r"scripts/[^/]+\.py$", set()),
    # Tests compare these pages with the code.
    (r"(docs/content|crates/[^/]+/docs)/|(crates/[^/]+/)?README\.md$", {"linux"}),
    (r"docs/", set()),
    # Nothing that runs in Godot uses these.
    (r"(src|tests|editor|crates/(gdtidy|gdhealth))/", RUST),
    (r"crates/|Cargo\.(toml|lock)$|godot-versions\.json$", RUST | {"godot"}),
]]


def affected(path, gone):
    jobs = next((jobs for pattern, jobs in AREAS if pattern.match(path)), JOBS)
    # A test looks for the files the docs link to, wherever they are.
    return jobs | {"linux"} if gone else jobs


def gdsuite_outputs(jobs):
    systems = [name for name in ("linux", "windows") if name in jobs]
    runners = {"linux": "ubuntu-latest", "windows": "windows-latest"}
    # Each output has the name of its job.
    return {
        "lint": "lint" in jobs,
        "package": "lint" in jobs,
        "unit": [runners[name] for name in systems],
        "test": "godot" in jobs,
        "install-scripts": "install" in jobs,
    }


def gdsuite():
    event = os.environ["GITHUB_EVENT_NAME"]
    if event == "pull_request":
        # The checkout is the merge of the pull request into its base.
        base = git("rev-parse", "HEAD^1")
    elif event == "push" and os.environ["GITHUB_REF"] == "refs/heads/main":
        base = last_passed()
    else:
        return gdsuite_outputs(JOBS), "started by hand, or on a release branch"
    if not base:
        return gdsuite_outputs(JOBS), "no earlier passing run on main"
    jobs = set().union(*(affected(*change) for change in changes(base)))
    return gdsuite_outputs(jobs), f"what changed since {base[:7]} affects {', '.join(sorted(jobs)) or 'nothing here'}"


# What GDSuite Workbench is built from, apart from its own folder. The same as the
# paths of workbench.yml.
WORKBENCH_CRATES = re.compile(r"crates/(gdanalyzer|gdsyntax|gdtidy)/(src/|data/|Cargo\.toml$)|Cargo\.(toml|lock)$")
WORKBENCH_OWN = re.compile(r"apps/workbench/(tests/features/|(?!godot/|godot-tools\.toml$|.*\.md$))")
WORKBENCH_CI = re.compile(r"\.github/(workflows/workbench\.yml$|actions/(workbench-linux|setup-godot)/)")


def workbench():
    if os.environ["GITHUB_EVENT_NAME"] == "pull_request":
        # A change to the crates alone must keep Workbench building, and its unit
        # tests passing. Its end-to-end tests run once, on main.
        modes = any(WORKBENCH_OWN.match(path) or WORKBENCH_CI.match(path) for path, _ in changes(git("rev-parse", "HEAD^1")))
        return {"run": True, "modes": modes}, "Workbench changed" if modes else "only crates it uses changed: no end-to-end tests"
    run, why = untested_on_main()
    return {"run": run, "modes": run}, why


def untested_on_main():
    # The caches pull requests restore are only saved from main.
    for key in os.environ["CACHE_KEYS"].split():
        caches = api(f"actions/caches?key={key}&ref=refs/heads/main")["actions_caches"]
        if not any(cache["key"] == key for cache in caches):
            return True, f"main has no cache {key}"
    tree = git("rev-parse", "HEAD^{tree}")
    for pull in api(f"commits/{git('rev-parse', 'HEAD')}/pulls"):
        head = pull["head"]["sha"]
        # The same files: main did not move under the pull request.
        if api(f"git/commits/{head}")["tree"]["sha"] != tree:
            continue
        runs = api(f"actions/workflows/workbench.yml/runs?head_sha={head}&event=pull_request&status=success")
        for run in runs["workflow_runs"]:
            jobs = api(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
            passed = {job["name"] for job in jobs if job["conclusion"] == "success"}
            # A PR that only changed crates skipped the end-to-end tests.
            if {"Linux fast feedback", "modes"} <= passed:
                return False, f"#{pull['number']} passed with exactly these files"
    return True, "no pull request passed with exactly these files"


# Engine's docs are a site of their own, made with the code of GDSuite's.
ENGINE_DOCS = re.compile(r"docs/(content/engine/|components/engine-)|engine/")
SHARED_DOCS = re.compile(r"docs/(?!content/|playground/)|\.github/workflows/docs\.yml$")


def docs():
    if os.environ["GITHUB_EVENT_NAME"] != "pull_request":
        return {"gdsuite": True, "engine": True}, "every site is deployed at once"
    paths = [path for path, _ in changes(git("rev-parse", "HEAD^1"))]
    outputs = {
        "gdsuite": any(not ENGINE_DOCS.match(path) for path in paths),
        "engine": any(ENGINE_DOCS.match(path) or SHARED_DOCS.match(path) for path in paths),
    }
    return outputs, f"the changes affect the docs of {' and '.join(name for name, run in outputs.items() if run)}"


def macos():
    if os.environ["GITHUB_EVENT_NAME"] != "schedule":
        return {"run": True}, "a pull request changed code for macOS, or started by hand"
    base = last_passed("workbench-macos.yml")
    if not base:
        return {"run": True}, "no earlier passing run on main"
    run = any(WORKBENCH_OWN.match(path) or WORKBENCH_CRATES.match(path) for path, _ in changes(base))
    return {"run": run}, f"Workbench {'changed' if run else 'did not change'} since {base[:7]}"


EVERYTHING = {
    gdsuite: gdsuite_outputs(JOBS),
    workbench: {"run": True, "modes": True},
    docs: {"gdsuite": True, "engine": True},
    macos: {"run": True},
}


def main(command):
    try:
        outputs, why = command()
    except subprocess.CalledProcessError as error:
        outputs, why = EVERYTHING[command], f"could not tell ({error})"
    line = f"{'Testing' if any(outputs.values()) else 'Nothing to test'}: {why}"
    print(line)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(line, file=summary)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        for name, value in outputs.items():
            print(f"{name}={json.dumps(value)}", file=out)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["gdsuite"]:
            main(gdsuite)
        case ["workbench"]:
            main(workbench)
        case ["docs"]:
            main(docs)
        case ["macos"]:
            main(macos)
        case _:
            raise SystemExit("usage: ci_plan.py gdsuite|workbench|docs|macos")
