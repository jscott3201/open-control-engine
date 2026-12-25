"""The outputs of the limited PID controllers over a sequence of frames, from ``oracle.py``.

    python3 tools/pid-held-input-step/frames.py > crates/oce-blocks/tests/fixtures/held_input/pid_frames.jsonl

``fuzz.py`` compares one step. A block adds the hold around it: which error acts over which
interval, and which error the output shows. This script works out what a controller shows in
continuous time when its error is a staircase: constant over each segment, and the new value from the
instant a segment starts. It knows no frame period. A test drives the block through the same
staircase at any period that meets the starts of the segments, and every frame has to show the value
of its time.

One JSON object a line:

- ``case``, ``mode`` (PI, PD or PID), and the parameters ``k``, ``ti``, ``td``, ``ni``, ``nd``,
  ``y_min`` and ``y_max``;
- ``x_i`` and ``x_d``, the states at time 0, and ``e``, the error over the first segment;
- ``grid``, the time in seconds between the rows;
- ``rows``, each ``[time, e, y, x_i, x_d]``: the error from that time on, and the output and the states
  at it. A state that the mode does not have is null;
- ``switches``, per segment: how often the output left or reached a limit in it.

Every number is a string: the shortest decimal that reads back as the same double for an input, and
the exact value to 25 digits for an output or a state. Every time is a multiple of ``grid``, a power
of two, so a period adds up without rounding. Standard library only.
"""

import json
from decimal import Context, Decimal
from fractions import Fraction

from oracle import Piecewise

EXACT = Context(prec=400, Emax=999999999999999999, Emin=-999999999999999999, traps=[])
SHOWN = Context(prec=25)

DEFAULTS = dict(k=1.0, ti=0.5, td=0.1, ni=0.9, nd=10.0, y_min=0.0, y_max=1.0)
WIDE = dict(y_min=-100.0, y_max=100.0)
FOUR = dict(k=1.0, ti=20.0, td=10.0, ni=1.0, nd=10.0, y_min=0.0, y_max=1.0)

# name, mode, parameters, x_i, x_d, grid, segments of (duration, error)
CASES = [
    ("PI between the limits", "PI", dict(DEFAULTS, **WIDE), 0.25, 0.0, 0.25, [(4, 0.75), (2, -1.5), (4, 0.3)]),
    ("PI held at the upper limit", "PI", DEFAULTS, 0.0, 0.0, 0.25, [(16, 2.0)]),
    ("PI held at the lower limit", "PI", DEFAULTS, 0.5, 0.0, 0.25, [(16, -1.0)]),
    ("PI released from the upper limit", "PI", DEFAULTS, 0.0, 0.0, 0.25, [(4, 2.0), (4, 0.0), (4, 0.1)]),
    ("PI leaves the upper limit and reaches the lower", "PI", dict(DEFAULTS, ti=10.0), 3.0, 0.0, 0.5, [(64, -0.7)]),
    ("PI leaves the lower limit and reaches the upper", "PI", dict(DEFAULTS, ti=10.0), -3.0, 0.0, 0.5, [(64, 0.7)]),
    ("PD between the limits", "PD", dict(DEFAULTS, td=4.0, **WIDE), 0.0, 0.5, 0.25, [(2, 0.75), (2, -1.5), (4, 0.3)]),
    ("PD at both limits", "PD", dict(DEFAULTS, td=4.0), 0.0, 0.5, 0.25, [(2, 0.75), (2, -1.5), (4, 0.3)]),
    ("PID between the limits", "PID", dict(DEFAULTS, td=4.0, **WIDE), 0.25, 0.5, 0.25, [(4, 0.75), (2, -1.5), (4, 0.3)]),
    ("PID kicked at the upper limit", "PID", DEFAULTS, 0.0, 0.0, 0.25, [(4, 2.0), (4, 3.0)]),
    ("PID, the error returns to zero", "PID", DEFAULTS, 0.0, 0.0, 0.25, [(4, 2.0), (8, 0.0)]),
    ("PID, equal time constants", "PID", dict(DEFAULTS, ti=2.0, ni=1.0, td=20.0), 0.0, -0.2, 0.25, [(8, 0.3), (8, -0.2)]),
    ("PID through four switches", "PID", FOUR, -2.8, 0.7, 0.5, [(128, 1.0)]),
    ("PID through four switches, mirrored", "PID", FOUR, 3.8, -0.7, 0.5, [(128, -1.0)]),
]


def shown(value):
    return None if value is None else str(SHOWN.create_decimal(value))


def exact(value):
    return EXACT.divide(Decimal(value.numerator), Decimal(value.denominator))


def row(time, p, mode, e, x_i, x_d):
    """The output with the error ``e`` beside the states."""
    k, error = Fraction(p["k"]), Fraction(e)
    w = k * error
    if x_i is not None:
        w += Fraction(x_i)
    if x_d is not None:
        w += k * Fraction(p["nd"]) * (error - Fraction(x_d))
    y = min(max(w, Fraction(p["y_min"])), Fraction(p["y_max"]))
    return [repr(float(time)), repr(float(e)), shown(exact(y)), shown(x_i), shown(x_d)]


def run(name, mode, p, x_i, x_d, grid, segments):
    with_i, with_d = mode in ("PI", "PID"), mode in ("PD", "PID")
    inputs = dict(p, x_i=x_i, x_d=x_d, e=segments[0][1], grid=grid)
    head = {key: repr(float(value)) for key, value in inputs.items()}
    x_i, x_d = Decimal(x_i) if with_i else None, Decimal(x_d) if with_d else None
    time, rows, switches = 0.0, [], []
    for index, (duration, e) in enumerate(segments):
        steps = int(duration / grid)
        assert steps * grid == duration
        start_i, start_d, count = x_i, x_d, 0
        for step in range(1, steps + 1):
            solution = Piecewise(
                with_i, with_d, p["k"], p["ti"], p["td"], p["ni"], p["nd"], p["y_min"], p["y_max"],
                e, start_i or 0, start_d or 0, step * grid,
            )
            x_i, x_d, count, _, _ = solution.run()
            last = step == steps and index + 1 < len(segments)
            rows.append(row(time + step * grid, p, mode, segments[index + 1][1] if last else e, x_i, x_d))
        time += duration
        switches.append(count)
    return dict(head, case=name, mode=mode, rows=rows, switches=switches)


if __name__ == "__main__":
    for case in CASES:
        print(json.dumps(run(*case), sort_keys=True))
