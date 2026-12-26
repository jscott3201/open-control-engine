"""What the OpenModelica pilots of the two PID classes have to show, from ``frames.py`` and ``oracle.py``.

    python3 tools/pid-held-input-step/pilots.py <directory>

The pilots (issue #1216) run ``PID`` and ``PIDWithReset`` in the pinned OpenModelica container on
inputs held between frames: ``PIDReleasedPilot``, ``PIDCrossingPilot``, ``PIDFourSwitchesPilot`` and
``PIDZeroErrorPilot`` in ``tools/openmodelica-event-reference/events``. This script gives the same
controllers the same inputs and writes the exact answers, one table a run,
``<run>.reference.csv``. It reads nothing from the engine and nothing from OpenModelica.
``crates/oce-conformance/tests/open_modelica_held_inputs/pid_step.rs`` compares both with it.

A line of a table is a frame:

- ``time``, and the inputs ``u_s``, ``u_m`` and ``trigger`` of the frame;
- ``y`` of the ``PID`` and ``y_resettable`` of the ``PIDWithReset``, which acts directly
  (``reverseActing = false``);
- ``x_i`` and ``x_i_resettable``, their integrator states;
- ``switches`` and ``switches_resettable``: how often the output left or reached a limit in the
  interval that ends at the frame.

Each value is the shortest decimal that reads back as the double nearest to the exact value.
Standard library only.
"""

import os
import sys
from decimal import Decimal
from fractions import Fraction

import frames

SETTLED = frames.DEFAULTS
FOUR = frames.FOUR
# No parameter at its default, and the filter slower than the anti-windup: Ti * Ni < Td / Nd.
SCALED = dict(k=2.0, ti=1.25, td=1.5, ni=0.25, nd=3.0, y_min=-0.5, y_max=1.5)

COLUMNS = ("time", "u_s", "u_m", "trigger", "y", "y_resettable", "x_i", "x_i_resettable",
           "switches", "switches_resettable")


def controller(mode, p, xi_start=0.0, yd_start=0.0, r=1.0, direction=1.0, y_reset=None):
    """The parameters of one instance. Without ``y_reset`` it is a ``PID``, which has no trigger."""
    return dict(mode=mode, p=p, xi_start=xi_start, yd_start=yd_start, r=r, direction=direction,
                y_reset=y_reset)


def error_after_kick(period):
    """The run of ``PIDZeroErrorPilot`` at one frame period: a row of inputs is a frame."""
    errors = [0, 0, 0.5, 0, 0, -0.125, 0, 0, 0.125, 0, 0]
    return dict(
        period=period, frames=11, start=0.0,
        inputs=[(k, 0.5 + error, 0.5, 0) for k, error in enumerate(errors)],
        controller=controller("PID", SETTLED, 0.5, 1.0),
        resettable=controller("PID", SETTLED, 0.5, -1.0, direction=-1.0, y_reset=0.5))


# run -> frame period, number of frames, time of the first, the inputs from a frame on (frame, u_s,
# u_m, trigger), and the two instances. The start and the errors of `released` up to 10 s and those of
# `four_switches` are the cases "PI released from the upper limit" and "PID through four switches"
# of frames.py.
RUNS = {
    "released": dict(
        period=0.25, frames=49, start=0.0,
        inputs=[(0, 2.5, 0.5, 0), (16, 0.5, 0.5, 0), (32, 0.1, 0.0, 0), (40, 0.5, 0.5, 0)],
        controller=controller("PI", SETTLED),
        resettable=controller("PI", SETTLED, 1.0, direction=-1.0, y_reset=1.0)),
    "crossing": dict(
        period=0.25, frames=49, start=8.0,
        inputs=[(0, -0.7, 0.0, 1), (16, 0.7, 0.0, 0), (32, 0.4375, 0.5, 0), (40, 0.5625, 0.5, 1)],
        controller=controller("PI", SETTLED, 3.0),
        resettable=controller("PID", SCALED, -6.0, 3.0, r=0.5, direction=-1.0, y_reset=0.25)),
    "four_switches": dict(
        period=0.5, frames=97, start=0.0,
        inputs=[(0, 1.5, 0.5, 0), (96, 1.4375, 0.5, 0)],
        controller=controller("PID", FOUR, -2.8, 3.0),
        resettable=controller("PID", FOUR, 3.8, -3.0, direction=-1.0, y_reset=3.8)),
}
RUNS.update(("zero_error.period-" + repr(period).removesuffix(".0"), error_after_kick(period))
            for period in (0.25, 5.0, 20.0, 60.0, 900.0))


def held(staircase, count):
    """The inputs of each frame."""
    rows = []
    for k in range(count):
        rows.append([row for row in staircase if row[0] <= k][-1][1:])
    return rows


def answer(mode, p, period, errors, x_i, x_d):
    """A row ``[time, e, y, x_i, x_d]`` and the switches before it, for each frame of ``errors``."""
    first = frames.row(0.0, p, mode, errors[0], x_i, x_d if mode == "PID" else None)
    # One segment a frame. The last one only shows the last frame's own error.
    run = frames.run("", mode, p, x_i, x_d, period, [(period, error) for error in errors])
    return [first] + run["rows"][:-1], [0] + run["switches"][:-1]


def shown(instance, inputs, period):
    """``y``, ``x_i`` and the switches of one instance at every frame."""
    mode, p = instance["mode"], instance["p"]
    k, nd = Fraction(p["k"]), Fraction(p["nd"])
    errors = [instance["direction"] * (u_s - u_m) / instance["r"] for u_s, u_m, _ in inputs]
    # Derivative.mo starts its filter where the derivative term is yd_start.
    x_d = frames.exact(Fraction(errors[0]) - Fraction(instance["yd_start"]) / (k * nd))
    rows, switches = answer(mode, p, period, errors, Decimal(instance["xi_start"]), x_d)
    for at in range(1, len(inputs)):
        rises = inputs[at][2] and not inputs[at - 1][2]
        if instance["y_reset"] is None or not rises:
            continue
        # when trigger: reinit(x_i, y_reset - (P + D)), with the frame's own error.
        e, x_d = Fraction(errors[at]), rows[at][4]
        derivative = 0 if x_d is None else k * nd * (e - Fraction(x_d))
        x_i = frames.exact(Fraction(instance["y_reset"]) - (k * e + derivative))
        after, later = answer(mode, p, period, errors[at:], x_i, Decimal(x_d or 0))
        rows, switches = rows[:at] + after, switches[:at + 1] + later[1:]
    return [(row[2], row[3]) for row in rows], switches


def table(name, run):
    inputs = held(run["inputs"], run["frames"])
    first, switches = shown(run["controller"], inputs, run["period"])
    second, later = shown(run["resettable"], inputs, run["period"])
    lines = []
    for k, row in enumerate(inputs):
        values = [run["start"] + k * run["period"], *row, first[k][0], second[k][0], first[k][1],
                  second[k][1], switches[k], later[k]]
        # Adding 0.0 writes the zero of an underflow without a sign.
        lines.append(" ".join(repr(float(value) + 0.0) for value in values))
    title = "pid_step_{}".format(name.replace(".", "_").replace("-", "_"))
    return "#1\n# columns: {}\ndouble {}({},{})\n{}\n".format(
        " ".join(COLUMNS), title, len(lines), len(COLUMNS), "\n".join(lines))


if __name__ == "__main__":
    for name, run in RUNS.items():
        path = os.path.join(sys.argv[1], name + ".reference.csv")
        with open(path, "w", newline="\n") as handle:
            handle.write(table(name, run))
