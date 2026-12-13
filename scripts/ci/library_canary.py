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
VERSION = re.compile(rb'("S231:translationSoftwareVersion"\s*:\s*)"[^"\\\s]+"')
MUTANT = re.compile(r"mutants/[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*\.oce")
COMMENT_LIMIT = 60_000


def bundles(root: Path, reader: Path) -> tuple[str, dict[Path, dict]]:
    """Cross-check the validated index against the tree before reporting any verdict."""
    # Index::read bounds input, validates paths, unique ids/directories and stamps
    # (including both nulls for drafts). Consume exactly the bytes it accepted.
    with (root / "registry.json").open("rb") as source:
        index = json.loads(
            subprocess.run(
                [reader], stdin=source, stdout=subprocess.PIPE, check=True
            ).stdout
        )
    rows = index["bundles"]
    if {row["kind"] for row in rows} != {"fault", "routine"}:
        raise ValueError("empty or unknown library bundle kind")
    paths = {Path(row["path"]): row for row in rows}
    # Faults have fixed depth. Routines may share arbitrarily deep grouping
    # directories, but every branch must lead to a registered bundle.
    expected = set(paths)
    for path, row in paths.items():
        if row["kind"] == "routine":
            expected.update(parent for parent in path.parents if len(parent.parts) > 2)
    found = {
        directory.relative_to(root)
        for pattern in ("faults/*/*", "routines/g36/**/*")
        for directory in root.glob(pattern)
        if directory.is_dir()
        and not (
            directory.name == "mutants" and directory.parent.relative_to(root) in paths
        )
    }
    if found != expected:
        raise ValueError(f"directories disagree with registry: {found ^ expected}")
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
        required = {
            p
            for p, row in paths.items()
            if marker != "receipt.json" or row["status"] != "draft"
        }
        if found != required:
            raise ValueError(f"{marker} disagrees with registry: {found ^ required}")
    return index["engine_version"], paths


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


def normalized(data: bytes) -> bytes | None:
    masked, count = VERSION.subn(rb'\1""', data)
    if count != 1 or data.count(b'"S231:translationSoftwareVersion"') != 1:
        return None
    return masked


def compare_stamp(
    oce: Path, directory: Path, row: dict, version: str, receipt: dict
) -> list[str]:
    stamp = row["verified"]
    if not all(receipt[k] for k in ("content_id", "engine_version", "spec_id")):
        raise ValueError(f"{directory}: unrecognised stamp")
    drift = []
    identity = run(oce, directory, "id", "graph.cxf.jsonld")
    if identity.returncode or not (
        identity.stdout.decode().strip()
        == receipt["content_id"]
        == row["content_id"]
        == stamp["content_id"]
    ):
        drift.append("id")
    score = receipt["body"]["mutants"]
    if (
        not version == stamp["engine_version"] == receipt["engine_version"]
        or stamp["spec_id"] != receipt["spec_id"]
        or stamp["mutants"]["caught"] != score["caught"]
        or stamp["mutants"]["total"] != score["total"]
    ):
        drift.append("receipt (registry stamp)")
    return drift


def check(
    oce: Path, directory: Path, scratch: Path, row: dict, version: str
) -> tuple[list[str], int, int]:
    draft = row["status"] == "draft"
    vectors = json.loads((directory / "vectors.json").read_bytes())
    listed = [mutant["path"] for mutant in vectors.get("mutants", [])]
    mutants = sorted(p.relative_to(directory) for p in directory.glob("mutants/*.oce"))
    if any(not MUTANT.fullmatch(str(path)) for path in mutants):
        raise ValueError(f"{directory}: unrecognised mutant name")
    expected = {str(p.with_suffix(".cxf.jsonld")) for p in mutants}
    committed = {
        str(p.relative_to(directory)) for p in directory.glob("mutants/*.cxf.jsonld")
    }
    if (
        (not draft and not mutants)
        or expected != committed
        or sorted(expected) != sorted(listed)
    ):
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
        stored = normalized(
            (directory / source.with_suffix(".cxf.jsonld")).read_bytes()
        )
        if stored is None:
            raise ValueError(f"{directory}/{source}: unrecognised translator version")
        if emit.returncode or normalized(output.read_bytes()) != stored:
            drift.append(f"emit (`{source}`)")

    original = None if draft else (directory / "receipt.json").read_bytes()
    receipt = None if original is None else json.loads(original)
    if not draft:
        if not isinstance(receipt, dict):
            raise ValueError(f"{directory}: invalid receipt")
        drift.extend(compare_stamp(oce, directory, row, version, receipt))

    verify = run(
        oce,
        directory,
        "verify",
        "vectors.json",
        "--subject",
        "graph.cxf.jsonld",
        *([] if draft else ["--require-mutants-caught"]),
        "--out",
        str(scratch),
    )
    fresh = (scratch / "receipt.json").read_bytes()
    result = json.loads(fresh)
    body = result["body"]
    passed = body["totals"]["scenarios"]["pass"]
    caught = body.get("mutants", {}).get("caught", 0)
    if (
        verify.returncode
        or not result["passed"]
        or passed != len(vectors["scenarios"])
        or (
            not draft
            and (caught != len(mutants) or body["mutants"]["total"] != len(mutants))
        )
    ):
        drift.append("verify")
    if receipt is not None:
        if result["spec_id"] != row["verified"]["spec_id"]:
            drift.append("spec_id")
        if result["engine_version"] == receipt["engine_version"] and fresh != original:
            drift.append("receipt")
    return drift, passed, caught


def replay(root: Path, oce: Path) -> str:
    version, paths = bundles(root, oce.parent / "examples/read_index")
    findings = []
    scenarios = mutants = 0
    drafts = sum(row["status"] == "draft" for row in paths.values())
    for path, row in sorted(paths.items()):
        with TemporaryDirectory() as temp:
            drift, passed, caught = check(
                oce.resolve(), root / path, Path(temp), row, version
            )
        scenarios += passed
        mutants += caught
        if drift:
            findings.append(f"- `{path}`: {', '.join(drift)}")
    summary = (
        f"{len(paths)} bundles checked ({drafts} drafts); {scenarios} scenarios passed; "
        f"{mutants} mutants caught; {len(findings)} bundles with drift."
    )
    return "\n".join([summary, *findings])


def gh(*args: str, body: str | None = None) -> str:
    return subprocess.run(
        ["gh", *args], input=body, text=True, stdout=subprocess.PIPE, check=True
    ).stdout.strip()


def comment(header: str, lines: list[str]) -> str:
    """Keep whole findings, reserving room for the exact omitted count."""
    full = "\n".join([header, *lines])
    if len(full) <= COMMENT_LIMIT:
        return full
    used = len(header)
    for index, line in enumerate(lines):
        omitted = len(lines) - index - 1
        suffix = (
            f"\n… and {omitted} more bundles with drift (see the run log)"
            if omitted
            else ""
        )
        used += 1 + len(line)
        if used + len(suffix) > COMMENT_LIMIT:
            return "\n".join(
                [
                    header,
                    *lines[:index],
                    f"… and {omitted + 1} more bundles with drift (see the run log)",
                ]
            )
    raise ValueError("unable to bound drift report")


def publish(report: str, revision: str) -> None:
    """Called inside the workflow's repository-wide library-drift concurrency group."""
    print(f"Library: {revision}\n{report}")
    summary, *lines = report.splitlines()
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("invalid library commit")
    if not re.fullmatch(
        r"[1-9]\d* bundles checked \(\d+ drafts\); \d+ scenarios passed; "
        rf"\d+ mutants caught; {len(lines)} bundles with drift\.",
        summary,
    ) or any(not line.startswith("- `") for line in lines):
        raise ValueError("incomplete canary report")
    event = os.environ["GITHUB_EVENT_NAME"]
    if event != "schedule" and not (
        event == "workflow_dispatch"
        and os.environ["GITHUB_REF"] == "refs/heads/development"
    ):
        print(f"Publishing skipped for {os.environ['GITHUB_REF']}")
        return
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
    metadata = f"{url}\nLibrary: `{revision}`"
    if not lines:
        if numbers:
            gh(
                "issue",
                "close",
                numbers[0],
                "--comment",
                f"Drift cleared: {metadata}\n\n{summary}",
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
            f"Library maintainers: review these differences before advancing ENGINE_PIN.\n\n{metadata}",
        )
    else:
        issue = numbers[0]
    gh(
        "issue",
        "comment",
        issue,
        "--body-file",
        "-",
        body=comment(f"{metadata}\n\n{summary}", lines),
    )


if __name__ == "__main__":
    if sys.argv[1] == "--publish":
        _, _, filename, commit = sys.argv
        publish(Path(filename).read_text(), commit)
    else:
        _, first, second = sys.argv
        print(replay(Path(first), Path(second)))
