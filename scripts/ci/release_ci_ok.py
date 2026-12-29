"""Release aggregate: require every result, including the event-specific canary result."""

import json
import os

JOBS = frozenset(
    [
        "test-suite",
        "fmt",
        "file-size-cap",
        "no-secret-scan",
        "gate-fixtures",
        "unused-deps",
        "default-no-db",
        "golden-gen-firewall",
        "clippy",
        "build",
        "rustdoc",
        "deny",
        "gate",
        "docs-section",
        "docs-book",
        "determinism-matrix",
        "determinism-compare",
        "std-build-windows",
        "library-canary",
    ]
)


def check(event: str, needs: dict) -> None:
    if event not in ("schedule", "workflow_dispatch", "pull_request", "push"):
        raise ValueError(f"unknown release event: {event}")
    if not isinstance(needs, dict) or needs.keys() != JOBS:
        raise ValueError("incomplete or unexpected release job set")
    expected = dict.fromkeys(JOBS, "success")
    if event in ("pull_request", "push"):
        expected["library-canary"] = "skipped"
    bad = {}
    for job, data in sorted(needs.items()):
        result = data.get("result") if isinstance(data, dict) else None
        print(f"{job}: {result}")
        if result != expected[job]:
            bad[job] = result
    if bad:
        raise ValueError(f"unexpected release results: {bad}")


if __name__ == "__main__":
    check(os.environ["GITHUB_EVENT_NAME"], json.loads(os.environ["NEEDS_JSON"]))
