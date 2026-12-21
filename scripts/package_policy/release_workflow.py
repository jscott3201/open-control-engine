"""Guard the approved release workflow's raw bytes, not YAML or shell semantics."""

import hashlib

# Approval witness for release.yml as re-pinned for oce-cadence (twelfth private member, issue
# #1190), after oce-bind (eleventh private member, issue #1113), after oce-registry (tenth private
# member, issue #989), after oce-diff (issue #665; previously when its verify job began prefetching the tool workspaces
# the tests build offline, issue #610, when oce-verify became the eighth private member,
# issue #519, for oce-vocab, issue #499, oce-cli, issue #489, oce-author, issue #463, oce-replay,
# issue #445, the firmware image, GitHub #449, and when the member count fell to 12, GitHub #391).
# Intentional changes follow the procedure in docs/ci-and-the-gate.md (the package validator).
# Never derive the expected digest from the candidate workflow at validation time.
EXPECTED_SHA256 = "fef2b6b5acab7b70ab08dec997e19b96d9cbf3a14874d13ada53e22a553cdfba"


class WorkflowError(ValueError):
    """The candidate bytes differ from the approved release workflow."""


def validate(workflow: bytes) -> None:
    """Accept only the approved raw bytes; reject all drift without decoding."""

    if hashlib.sha256(workflow).hexdigest() != EXPECTED_SHA256:
        raise WorkflowError("release workflow bytes differ from the approved SHA-256")
