"""Replay a library checkout offline. Only --publish needs GitHub access."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

LABEL = "library-drift"
TITLE = "Library bundles differ from the engine under test"
VERSION = re.compile(rb'("S231:translationSoftwareVersion"\s*:\s*)"[^"\\]*"')


def bundles(root: Path) -> list[Path]:
    """Cross-check both indexes against the tree so a partial scan cannot clear drift."""
    faults = json.loads((root / "faults/registry.json").read_bytes())["rules"]
    routines = json.loads((root / "routines/registry.json").read_bytes())["routines"]
    paths = [Path("faults", row["family"], row["id"]) for row in faults]
    paths.extend(Path("routines", row["directory"]) for row in routines)
    if not faults or not routines or len(paths) != len(set(paths)):
        raise ValueError("empty or duplicate library registry entries")
    for path in paths:
        if not (path.match("faults/*/*") or path.is_relative_to("routines/g36")):
            raise ValueError(f"unknown bundle location: {path}")
        if not re.fullmatch(r"[\w/-]+", str(path)) or path.is_absolute():
            raise ValueError(f"invalid bundle path: {path}")
    for marker in (
        "graph.oce",
        "graph.cxf.jsonld",
        "receipt.json",
        "vectors.json",
        "card.md",
    ):
        found = {
            file.parent.relative_to(root)
            for folder in ("faults", "routines")
            for file in (root / folder).rglob(marker)
        }
        if found != set(paths):
            raise ValueError(
                f"{marker} disagrees with registries: {found ^ set(paths)}"
            )
    return sorted(paths)


def run(oce: Path, directory: Path, *args: str) -> subprocess.CompletedProcess[bytes]:
    result = subprocess.run(
        [oce, *args], cwd=directory, capture_output=True, check=False
    )
    # Only a negative verdict is drift. Refusals (2), crashes and invocation
    # errors give us no comparison and must not resolve an existing issue.
    if result.returncode not in (0, 1):
        print(result.stderr.decode(errors="replace"), file=sys.stderr)
        result.check_returncode()
    return result


def check(oce: Path, directory: Path, scratch: Path) -> tuple[list[str], int, int]:
    vectors = json.loads((directory / "vectors.json").read_bytes())
    listed = [row["path"] for row in vectors["mutants"]]
    mutants = sorted(p.relative_to(directory) for p in directory.glob("mutants/*.oce"))
    expected = {str(p.with_suffix(".cxf.jsonld")) for p in mutants}
    committed = {
        str(p.relative_to(directory)) for p in directory.glob("mutants/*.cxf.jsonld")
    }
    if not mutants or expected != committed or sorted(expected) != sorted(listed):
        raise ValueError(f"{directory}: missing, duplicate or unlisted mutant")

    drift = []
    for source in [Path("graph.oce"), *mutants]:
        output = scratch / source.with_suffix(".cxf.jsonld").name
        output.unlink(missing_ok=True)
        emit = run(
            oce,
            directory,
            "emit",
            str(source),
            "--namespace",
            "urn:open-control-library:bundle:",
            "-o",
            str(output),
        )
        stored = (directory / source.with_suffix(".cxf.jsonld")).read_bytes()
        if emit.returncode or VERSION.sub(rb'\1""', output.read_bytes()) != VERSION.sub(
            rb'\1""', stored
        ):
            drift.append(f"emit ({source})")

    original = (directory / "receipt.json").read_bytes()
    receipt = json.loads(original)
    # Switch the stamp source to generated registry.json when library #110 lands.
    stamp = receipt["content_id"]
    # verification_coverage.py also checks the card's verified block.
    front = (directory / "card.md").read_text().split("---\n")[1]
    card = re.search(
        r'^verified:\n(?:  .*\n)*?  content_id: "([^"]+)"$', front, re.MULTILINE
    )
    if not card or not stamp or not receipt["engine_version"]:
        raise ValueError(f"{directory}: unrecognised stamp")
    identity = run(oce, directory, "id", "graph.cxf.jsonld")
    if (
        identity.returncode
        or identity.stdout.decode().strip() != stamp
        or card[1] != stamp
    ):
        drift.append("id")

    verify = run(
        oce,
        directory,
        "verify",
        "vectors.json",
        "--subject",
        "graph.cxf.jsonld",
        "--require-mutants-caught",
        "--out",
        str(scratch),
    )
    fresh = (scratch / "receipt.json").read_bytes()
    result = json.loads(fresh)
    body = result["body"]
    passed = body["totals"]["scenarios"]["pass"]
    caught = body["mutants"]["caught"]
    if (
        verify.returncode
        or not result["passed"]
        or passed != len(vectors["scenarios"])
        or caught != len(mutants)
        or body["mutants"]["total"] != len(mutants)
    ):
        drift.append("verify")
    if result["engine_version"] == receipt["engine_version"] and fresh != original:
        drift.append("receipt")
    return drift, passed, caught


def replay(root: Path, oce: Path) -> str:
    paths = bundles(root)
    findings = []
    scenarios = mutants = 0
    for path in paths:
        with TemporaryDirectory() as temp:
            drift, passed, caught = check(oce.resolve(), root / path, Path(temp))
        scenarios += passed
        mutants += caught
        if drift:
            findings.append(f"- `{path}`: {', '.join(drift)}")
    summary = (
        f"{len(paths)} bundles checked; {scenarios} scenarios passed; "
        f"{mutants} mutants caught; {len(findings)} bundles with drift."
    )
    return "\n".join([summary, *findings])


def gh(*args: str, body: str | None = None) -> str:
    return subprocess.run(
        ["gh", *args], input=body, text=True, stdout=subprocess.PIPE, check=True
    ).stdout.strip()


def publish(report: str) -> None:
    """Called inside the workflow's repository-wide library-drift concurrency group."""
    print(report)
    summary, *lines = report.splitlines()
    if not summary.endswith(f"; {len(lines)} bundles with drift."):
        raise ValueError("incomplete canary report")
    # List directly rather than waiting for a newly created issue to be searchable.
    numbers = gh(
        "api",
        "--paginate",
        f"repos/{{owner}}/{{repo}}/issues?state=open&labels={LABEL}",
        "--jq",
        f'.[] | select(.pull_request == null and .title == "{TITLE}") | .number',
    ).splitlines()
    if len(numbers) > 1:
        raise ValueError("multiple open library drift issues")
    url = f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    if not lines:
        if numbers:
            gh(
                "issue",
                "close",
                numbers[0],
                "--comment",
                f"Drift cleared: {url}\n\n{summary}",
            )
        return
    if not numbers:
        labels = gh(
            "api", "--paginate", "repos/{owner}/{repo}/labels", "--jq", ".[].name"
        )
        if LABEL not in labels.splitlines():
            gh("label", "create", LABEL, "--color", "D4C5F9")
        issue = gh(
            "issue",
            "create",
            "--title",
            TITLE,
            "--label",
            LABEL,
            "--body",
            "Library maintainers: review these differences before advancing ENGINE_PIN.",
        )
    else:
        issue = numbers[0]
    gh("issue", "comment", issue, "--body-file", "-", body=f"{url}\n\n{report}")


if __name__ == "__main__":
    _, first, second = sys.argv
    if first == "--publish":
        publish(Path(second).read_text())
    else:
        print(replay(Path(first), Path(second)))
