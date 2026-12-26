#!/usr/bin/env python3
"""Project one pilot's OpenModelica result onto its frames, one canonical table per scenario.

    python3 -I canonicalize.py <PilotName> <result.csv> <output directory> [<tolerance> <period>]

The pilots (issue #670) drive each class at frames 0, 1, ..., 9 s through a held table.
OpenModelica writes a row at every output instant and two rows at every event (before and
after), and the table's event for frame k lands a little after k s (1e-10 * (k + 1) s on these
runs). The rows of frame k are those within 1e-6 s of k; the row kept is the last of them, the
values after any event at the frame, as the Building 33 extraction keeps them. If OpenModelica
writes more than one row at t = 0, they must agree on every kept column, or the script stops:
frame 0 is compared with the initialisation values.

For each scenario (the one-block pilots' `initiallyTrue` and `risingAfterStart` instances, and
the single scenario of `OnCounterChangePilot` and `IntegratorWithResetRampPilot`) the script
writes a Modelica `#1` text table with the engine model's inputs, in port order, then `y`,
every value as Python's `repr` of OpenModelica's printed number (Booleans as 1.0 and 0.0). The frame instant,
not the event's time, is the table's time. Nothing here knows an expected output.

The pulse-event pilots (`PULSE_PILOTS`, issue #800) and `StagePilot` (`STAGE_TRACES`, issue #874:
twenty frames, one table `stage.canonical.csv` with each trace's `u` and OpenModelica's `y` per
hold duration and per way of driving the input) are projected the same way, but keep the last
row at frame 0 as at every other frame.

The two Stage pilots whose hold is not tied to the frame grid (`STAGE_FRAME_PILOTS`, issues #874
and #883) get two tables each. `<stem>.canonical.csv` is the frame projection, as above, with the
frame instants `k / rate`. `<stem>.firings.csv` lists every firing of the `when` of each
sample-driven instance, at whatever instant OpenModelica took it: a row of the result where the
instance's `tNext` differs from the row before is a firing, and the line holds the column name,
the row's time, and `u`, `y` and `tNext` in that row. It is read off the result alone.

The held-input pilots (`HELD_INPUT_PILOTS`, issues #1215 and #1216) are the only ones that take the
last two arguments. The solver tolerance of the run, as it was written, names the table,
`<stem>.tol-<tolerance>.canonical.csv`, and is not read otherwise. The frame period is the time
between two frames, in seconds. A frame's row is chosen as for
the pulse-event pilots. The column after `time` is `row_time`, the time OpenModelica gave that row:
the frame's own time, or that of the table's event a little after it.
"""

import csv
import math
import os
import re
import sys

FRAMES = 10
WINDOW = 1e-6


def scenarios(slug, ports):
    """The two trigger scenarios of a one-block pilot: each instance's ports, then `y`."""
    return [
        (slug, stem, [(port, "{}.{}".format(instance, port)) for port in ports + ["y"]])
        for instance, stem in (("initiallyTrue", "initially_true"),
                               ("risingAfterStart", "rising_after_start"))
    ]


# Pilot -> [(table-name stem, file stem, [(column, OpenModelica result column)])]. The columns
# are the engine model's inputs in port order, then its output `y`.
PILOTS = {
    "OnCounterPilot": scenarios("integers_on_counter", ["trigger", "reset"]),
    "TriggeredSamplerPilot": scenarios("discrete_triggered_sampler", ["u", "trigger"]),
    "TriggeredMaxPilot": scenarios("discrete_triggered_max", ["u", "trigger"]),
    "IntegratorWithResetPilot": scenarios(
        "reals_integrator_with_reset", ["u", "y_reset_in", "trigger"]),
    "PIDWithResetPilot": scenarios("reals_pid_with_reset", ["u_s", "u_m", "trigger"]),
    # `Change` feeding `OnCounter`: the model's inputs are `Change.u` and `OnCounter.reset`.
    "OnCounterChangePilot": [("integers_on_counter", "change_pulses", [
        ("u", "consecutivePulsesChange.u"),
        ("reset", "consecutivePulses.reset"),
        ("y", "consecutivePulses.y"),
    ])],
    "IntegratorWithResetRampPilot": [("reals_integrator_with_reset", "ramp", [
        (port, "ramp." + port) for port in ("u", "y_reset_in", "trigger", "y")
    ])],
}


# The pulse-event pilots of issue #800: pilot -> (table-name stem, file stem, first frame time,
# [(column, OpenModelica result column)]). Columns are the engine model's inputs, then its
# outputs. Frame k is at `start + k` s. Unlike the pilots above, frame 0 keeps the LAST row at the
# start, the values after the start's event iteration: a sample instant at the start fires a
# `when` there (decision 3 of docs/design/pulse-event-inputs.md), and `Latch` and `Toggle` read
# the initialisation pulse of a `Change`.
PULSE_PILOTS = {
    "PulseConsumersPilot": ("pulse_events", "consumers", 0.0, [
        ("u", "uB.y"), ("uR", "inputs.y[2]"), ("um", "inputs.y[3]"), ("clr", "clrB.y"),
        ("lvl", "lvlB.y"), ("b", "bB.y"), ("x", "xB.y"),
        ("sampler", "sampler.y"), ("maxer", "maxer.y"), ("mean", "mean.y"),
        ("integ", "integ.y"), ("pid", "pid.y"), ("lat", "lat.y"), ("tog", "tog.y"),
        ("tim", "tim.y"), ("cntNot", "cntNot.y"), ("cntOr", "cntOr.y"), ("cntPre", "cntPre.y"),
        ("latX", "latX.y"), ("togX", "togX.y"),
    ]),
    "SampleTriggerPilot": ("pulse_events", "sample_triggers", 0.0, [
        ("uR", "inputs.y[1]"), ("clr", "clrB.y"),
        ("c05", "c05.y"), ("c1", "c1.y"), ("c2", "c2.y"), ("c14", "c14.y"), ("c1h", "c1h.y"),
        ("t05", "t05.y"), ("t1", "t1.y"), ("t2", "t2.y"), ("t14", "t14.y"), ("tNot", "tNot.y"),
        ("lat", "lat.y"), ("mean", "mean.y"), ("maxer", "maxer.y"), ("integ", "integ.y"),
        ("pid", "pid.y"), ("tim", "tim.y"), ("tog", "tog.y"), ("latHol", "latHol.y"),
    ]),
    "SampleTriggerOffGridPilot": ("pulse_events", "sample_trigger_off_grid", 0.25, [
        ("uR", "inputs.y[1]"), ("clr", "clrB.y"),
        ("c1", "c1.y"), ("t1", "t1.y"), ("lat", "lat.y"), ("cPre", "cPre.y"),
    ]),
    "InitNegatedPilot": ("pulse_events", "init_negated", 0.0, [
        ("x1", "x1B.y"), ("x0", "x0B.y"), ("uR", "inputs.y[3]"), ("cntC1", "cntC1.y"),
        ("latC1", "latC1.y"), ("togC1", "togC1.y"), ("samC1", "samC1.y"), ("maxC1", "maxC1.y"),
        ("meanC1", "meanC1.y"), ("integC1", "integC1.y"), ("pidC1", "pidC1.y"),
        ("timC1", "timC1.y"), ("cntE1", "cntE1.y"), ("latE1", "latE1.y"), ("togE1", "togE1.y"),
        ("samE1", "samE1.y"), ("cntC0", "cntC0.y"), ("latC0", "latC0.y"), ("togC0", "togC0.y"),
        ("samC0", "samC0.y"), ("maxC0", "maxC0.y"), ("meanC0", "meanC0.y"),
        ("integC0", "integC0.y"), ("pidC0", "pidC0.y"), ("timC0", "timC0.y"), ("cntE0", "cntE0.y"),
        ("latE0", "latE0.y"), ("togE0", "togE0.y"), ("samE0", "samE0.y"), ("cntS", "cntS.y"),
        ("latS", "latS.y"), ("togS", "togS.y"), ("samS", "samS.y"), ("maxS", "maxS.y"),
        ("meanS", "meanS.y"), ("integS", "integS.y"), ("pidS", "pidS.y"), ("timS", "timS.y"),
    ]),
    "InitNegatedOffGridPilot": ("pulse_events", "init_negated_off_grid", 0.25, [
        ("x1", "x1B.y"), ("x0", "x0B.y"), ("uR", "inputs.y[3]"), ("cntC1", "cntC1.y"),
        ("latC1", "latC1.y"), ("togC1", "togC1.y"), ("samC1", "samC1.y"), ("maxC1", "maxC1.y"),
        ("meanC1", "meanC1.y"), ("integC1", "integC1.y"), ("pidC1", "pidC1.y"),
        ("timC1", "timC1.y"), ("cntE1", "cntE1.y"), ("latE1", "latE1.y"), ("togE1", "togE1.y"),
        ("samE1", "samE1.y"), ("cntC0", "cntC0.y"), ("latC0", "latC0.y"), ("togC0", "togC0.y"),
        ("samC0", "samC0.y"), ("maxC0", "maxC0.y"), ("meanC0", "meanC0.y"),
        ("integC0", "integC0.y"), ("pidC0", "pidC0.y"), ("timC0", "timC0.y"), ("cntE0", "cntE0.y"),
        ("latE0", "latE0.y"), ("togE0", "togE0.y"), ("samE0", "samE0.y"), ("cntS", "cntS.y"),
        ("latS", "latS.y"), ("togS", "togS.y"), ("samS", "samS.y"), ("maxS", "maxS.y"),
        ("meanS", "meanS.y"), ("integS", "integS.y"), ("pidS", "pidS.y"), ("timS", "timS.y"),
    ]),
    "InitMixturesPilot": ("pulse_events", "init_mixtures", 0.0, [
        ("x1", "x1B.y"), ("cntChaSam", "cntChaSam.y"), ("latChaSam", "latChaSam.y"),
        ("togChaSam", "togChaSam.y"), ("cntNotSam", "cntNotSam.y"), ("latNotSam", "latNotSam.y"),
        ("togNotSam", "togNotSam.y"), ("cntXorSam", "cntXorSam.y"), ("latXorSam", "latXorSam.y"),
        ("togXorSam", "togXorSam.y"), ("cntNotTru", "cntNotTru.y"), ("latNotTru", "latNotTru.y"),
        ("togNotTru", "togNotTru.y"), ("cntNotFal", "cntNotFal.y"), ("latNotFal", "latNotFal.y"),
        ("togNotFal", "togNotFal.y"), ("cntNotPre", "cntNotPre.y"), ("latNotPre", "latNotPre.y"),
        ("togNotPre", "togNotPre.y"), ("cntNotNot", "cntNotNot.y"), ("latNotNot", "latNotNot.y"),
        ("togNotNot", "togNotNot.y"), ("cntThree", "cntThree.y"), ("latThree", "latThree.y"),
        ("togThree", "togThree.y"), ("cntXorNot", "cntXorNot.y"), ("latXorNot", "latXorNot.y"),
        ("togXorNot", "togXorNot.y"),
    ]),
    "InitMixturesOffGridPilot": ("pulse_events", "init_mixtures_off_grid", 0.25, [
        ("x1", "x1B.y"), ("cntChaSam", "cntChaSam.y"), ("latChaSam", "latChaSam.y"),
        ("togChaSam", "togChaSam.y"), ("cntNotSam", "cntNotSam.y"), ("latNotSam", "latNotSam.y"),
        ("togNotSam", "togNotSam.y"), ("cntXorSam", "cntXorSam.y"), ("latXorSam", "latXorSam.y"),
        ("togXorSam", "togXorSam.y"), ("cntNotTru", "cntNotTru.y"), ("latNotTru", "latNotTru.y"),
        ("togNotTru", "togNotTru.y"), ("cntNotFal", "cntNotFal.y"), ("latNotFal", "latNotFal.y"),
        ("togNotFal", "togNotFal.y"), ("cntNotPre", "cntNotPre.y"), ("latNotPre", "latNotPre.y"),
        ("togNotPre", "togNotPre.y"), ("cntNotNot", "cntNotNot.y"), ("latNotNot", "latNotNot.y"),
        ("togNotNot", "togNotNot.y"), ("cntThree", "cntThree.y"), ("latThree", "latThree.y"),
        ("togThree", "togThree.y"), ("cntXorNot", "cntXorNot.y"), ("latXorNot", "latXorNot.y"),
        ("togXorNot", "togXorNot.y"),
    ]),
    "MixedFallbackPilot": ("pulse_events", "mixed_fallback", 0.0, [
        ("a", "aB.y"), ("b", "bB.y"), ("latA", "latA.y"), ("togC", "togC.y"), ("togD", "togD.y"),
        ("cntB", "cntB.y"),
    ]),
    "ClearRisePilot": ("pulse_events", "clear_rise", 1.5, [
        ("aS", "aS"), ("aT", "aT.y"), ("latS", "latS.y"), ("togS", "togS.y"),
        ("latT", "latT.y"), ("togT", "togT.y"),
    ]),
    "LatchClearPilot": ("pulse_events", "latch_clear", 0.0, [
        ("a", "aB.y"), ("b", "bB.y"), ("latA", "latA.y"), ("togA", "togA.y"), ("latB", "latB.y"),
        ("togB", "togB.y"), ("latC", "latC.y"), ("togC", "togC.y"), ("latD", "latD.y"),
        ("togD", "togD.y"), ("samD", "samD.y"), ("maxD", "maxD.y"), ("meanD", "meanD.y"),
        ("integD", "integD.y"), ("pidD", "pidD.y"),
    ]),
    # Issue #835: SampleTrigger in runs that start before t = 0, on its grid at the start (from
    # -6 and -5.5 s) and off it (from -4.25 s).
    "SampleTriggerNegativeStartPilot": ("pulse_events", "sample_trigger_negative_start", -6.0, [
        ("uR", "inputs.y[1]"), ("c1", "c1.y"), ("c15", "c15.y"), ("c2", "c2.y"), ("c3", "c3.y"),
        ("t1", "t1.y"), ("t15", "t15.y"), ("t2", "t2.y"), ("t3", "t3.y"),
    ]),
    "SampleTriggerNegativeStartShiftedPilot": (
        "pulse_events", "sample_trigger_negative_start_shifted", -5.5, [
            ("uR", "inputs.y[1]"), ("c1h", "c1h.y"), ("c1n", "c1n.y"), ("c2h", "c2h.y"),
            ("c2a", "c2a.y"), ("t1h", "t1h.y"), ("t1n", "t1n.y"), ("t2h", "t2h.y"),
            ("t2a", "t2a.y"),
        ]),
    "SampleTriggerNegativeStartOffGridPilot": (
        "pulse_events", "sample_trigger_negative_start_off_grid", -4.25, [
            ("uR", "inputs.y[1]"), ("c1", "c1.y"), ("c15", "c15.y"), ("c2", "c2.y"), ("c3", "c3.y"),
            ("c1h", "c1h.y"), ("c1n", "c1n.y"), ("c2h", "c2h.y"), ("c2a", "c2a.y"), ("t1", "t1.y"),
            ("t15", "t15.y"), ("t2", "t2.y"), ("t3", "t3.y"), ("t1h", "t1h.y"), ("t1n", "t1n.y"),
            ("t2h", "t2h.y"), ("t2a", "t2a.y"),
        ]),
}


def pulse_main(pilot, result, output):
    with open(result, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    data = [(float(row[0]), row) for row in rows[1:]]
    slug, stem, start, columns = PULSE_PILOTS[pilot]
    index = [header.index(source) for _, source in columns]
    lines = []
    for k in range(FRAMES):
        frame = start + k
        near = [row for time, row in data if abs(time - frame) <= WINDOW]
        if not near:
            raise SystemExit("{}: no row within {} s of t = {}".format(pilot, WINDOW, frame))
        values = [repr(float(near[-1][i])) for i in index]
        lines.append(" ".join([repr(frame)] + values))
    name = "openmodelica_{}_{}".format(slug, stem)
    text = "#1\n# columns: time {}\ndouble {}({},{})\n{}\n".format(
        " ".join(column for column, _ in columns), name, FRAMES, len(columns) + 1,
        "\n".join(lines))
    with open(os.path.join(output, "{}.canonical.csv".format(stem)), "w", newline="\n") as handle:
        handle.write(text)


# The Stage pilot of issue #874: (trace stem, instance prefix, the two hold durations, whether
# the held table drives a second copy). Twenty frames at 0 to 19 s. The table gets the trace's
# `u`, then OpenModelica's `y` per hold duration: `<stem>_s<hold>` for the copy driven inside the
# frame's sample event and `<stem>_t<hold>` for the copy driven from the held table. Each frame
# keeps the LAST row at its instant, the values after the frame's event iteration.
STAGE_FRAMES = 20
STAGE_TRACES = [
    ("top_latch", "topLatch", (0, 5), True),
    ("start_high_one", "startHighOne", (0, 3), True),
    ("start_high_two", "startHighTwo", (0, 3), True),
    ("start_high_four", "startHighFour", (0, 3), True),
    ("start_high_dip", "startHighDip", (0, 3), True),
    ("negative", "negative", (0, 3), True),
    ("zero_entry", "zeroEntry", (0, 2), True),
    ("one_stage", "oneStage", (0, 2), True),
    ("rise", "rise", (0, 3), True),
    ("sampled_ramp", "sampledRamp", (0, 2), True),
    ("ramp_down", "rampDown", (0, 2), True),
    ("alternate", "alternate", (0, 1), True),
    ("band_two", "bandTwo", (0, 2), True),
    ("band_four", "bandFour", (0, 2), True),
    ("not_a_number", "notANumber", (0, 3), False),
]


def stage_main(pilot, result, output):
    with open(result, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    data = [(float(row[0]), row) for row in rows[1:]]
    columns = []
    for stem, instance, holds, table in STAGE_TRACES:
        columns.append(("{}_u".format(stem), "{}S{}.u".format(instance, holds[0])))
        for hold in holds:
            columns.append(("{}_s{}".format(stem, hold), "{}S{}.y".format(instance, hold)))
            if table:
                columns.append(("{}_t{}".format(stem, hold), "{}T{}.y".format(instance, hold)))
    index = [header.index(source) for _, source in columns]
    lines = []
    for k in range(STAGE_FRAMES):
        near = [row for time, row in data if abs(time - k) <= WINDOW]
        if not near:
            raise SystemExit("{}: no row within {} s of t = {}".format(pilot, WINDOW, k))
        # Every copy of a trace must have been fed the same input at the frame.
        for stem, instance, holds, table in STAGE_TRACES:
            fed = {near[-1][header.index("{}{}{}.u".format(instance, source, hold))]
                   for hold in holds for source in ("ST" if table else "S")}
            if len(fed) != 1:
                raise SystemExit("{}: {} is fed {} at t = {}".format(pilot, stem, sorted(fed), k))
        values = [repr(float(near[-1][i])) for i in index]
        lines.append(" ".join([repr(float(k))] + values))
    text = "#1\n# columns: time {}\ndouble openmodelica_integers_stage({},{})\n{}\n".format(
        " ".join(column for column, _ in columns), STAGE_FRAMES, len(columns) + 1,
        "\n".join(lines))
    with open(os.path.join(output, "stage.canonical.csv"), "w", newline="\n") as handle:
        handle.write(text)


# The Stage pilots of issues #874 and #883 whose hold is not tied to the frame grid: pilot ->
# (file stem, frames, frames per second, [(trace stem, instance prefix, hold tags)]). A hold tag
# is the hold in tenths of a second, two digits. The canonical table gets each trace's `u`, then
# per hold `<stem>_s<tag>` (driven inside the frame's sample event) and `<stem>_t<tag>` (driven
# from the held table).
FOUR_HOLDS = ("03", "05", "15", "25")
FRAME_HOLDS = ("01", "03", "10")
STAGE_FRAME_PILOTS = {
    "StageOffGridPilot": ("stage_off_grid", 30, 1, [
        ("cross", "cross", FOUR_HOLDS),
        ("ramp", "ramp", FOUR_HOLDS),
        ("counterexample", "counterexample", ("03",)),
        ("late_expiry", "lateExpiry", ("25",)),
        ("top_stage", "topStage", FOUR_HOLDS),
        ("h_low", "hLow", ("05", "15")),
        ("h_high", "hHigh", ("05", "15")),
        ("eight", "eight", FOUR_HOLDS),
        ("start_low", "startLow", ("00", "15", "20")),
    ]),
    "StageTenthFramePilot": ("stage_tenth_frame", 200, 10, [
        ("cycle", "cycle", FRAME_HOLDS),
        ("alternate", "alternate", FRAME_HOLDS),
        ("top_stage", "topStage", FRAME_HOLDS),
    ]),
}


def stage_frames_main(pilot, result, output):
    with open(result, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    data = [(float(row[0]), row) for row in rows[1:]]
    stem, frames, rate, traces = STAGE_FRAME_PILOTS[pilot]
    columns = []
    for trace, instance, tags in traces:
        columns.append(("{}_u".format(trace), "{}S{}.u".format(instance, tags[0])))
        for tag in tags:
            columns.append(("{}_s{}".format(trace, tag), "{}S{}.y".format(instance, tag)))
            columns.append(("{}_t{}".format(trace, tag), "{}T{}.y".format(instance, tag)))
    index = [header.index(source) for _, source in columns]
    lines = []
    for k in range(frames):
        frame = k / rate
        near = [row for time, row in data if abs(time - frame) <= WINDOW]
        if not near:
            raise SystemExit("{}: no row within {} s of t = {}".format(pilot, WINDOW, frame))
        # Every copy of a trace must have been fed the same input at the frame.
        for trace, instance, tags in traces:
            fed = {near[-1][header.index("{}{}{}.u".format(instance, source, tag))]
                   for tag in tags for source in "ST"}
            if len(fed) != 1:
                raise SystemExit(
                    "{}: {} is fed {} at t = {}".format(pilot, trace, sorted(fed), frame))
        values = [repr(float(near[-1][i])) for i in index]
        lines.append(" ".join([repr(frame)] + values))
    text = "#1\n# columns: time {}\ndouble openmodelica_integers_{}({},{})\n{}\n".format(
        " ".join(column for column, _ in columns), stem, frames, len(columns) + 1,
        "\n".join(lines))
    with open(os.path.join(output, "{}.canonical.csv".format(stem)), "w", newline="\n") as handle:
        handle.write(text)
    firings = ["column,time,u,y,t_next"]
    for trace, instance, tags in traces:
        for tag in tags:
            u, y, t_next = (header.index("{}S{}.{}".format(instance, tag, variable))
                            for variable in ("u", "y", "tNext"))
            for (_, before), (time, row) in zip(data, data[1:]):
                if row[t_next] != before[t_next]:
                    firings.append("{}_s{},{}".format(trace, tag, ",".join(
                        repr(float(value)) for value in (time, row[u], row[y], row[t_next]))))
    with open(os.path.join(output, "{}.firings.csv".format(stem)), "w", newline="\n") as handle:
        handle.write("\n".join(firings) + "\n")


# The held-input pilots of issue #1215: pilot -> (table-name stem, file stem, [(column,
# OpenModelica result column)]). Columns are the engine model's inputs in port order, then its
# outputs, an instance's own where a pilot has two. `IntegratorWithResetRampPilot` is the ramp
# pilot above, simulated again at each tolerance of the sweep. `SampledIntegrandPilot` is
# recorded as a reference only: no test compares the engine with it yet.
HELD_INPUT_PILOTS = {
    "MovingAveragePilot": ("reals_moving_average", "held_input", [
        ("u", "meanWhole.u"), ("y_whole", "meanWhole.y"), ("y_split", "meanSplit.y"),
    ]),
    "DerivativePilot": ("reals_derivative", "held_input", [
        (port, "filter." + port) for port in ("k", "T", "u", "y")
    ]),
    "LimitSlewRatePilot": ("reals_limit_slew_rate", "held_input", [
        ("u", "limiter.u"), ("y", "limiter.y"),
    ]),
    "RampPilot": ("reals_ramp", "held_input", [
        (port, "limiter." + port) for port in ("u", "active", "y")
    ]),
    "TimerAccumulatingPilot": ("logical_timer_accumulating", "held_input", [
        ("u", "timerLong.u"), ("reset", "timerLong.reset"),
        ("y_long", "timerLong.y"), ("passed_long", "timerLong.passed"),
        ("y_short", "timerShort.y"), ("passed_short", "timerShort.passed"),
    ]),
    "IntegratorWithResetRampPilot": ("reals_integrator_with_reset", "held_input", [
        (port, "ramp." + port) for port in ("u", "y_reset_in", "trigger", "y")
    ]),
    "SampledIntegrandPilot": ("reals_integrator_with_reset", "sampled_integrand", [
        ("sample", "sampler.y"), ("samples", "samples.y"), ("u", "integral.u"),
        ("y", "integral.y"),
    ]),
}


# The pilots of the two PID classes (issue #1216): pilot -> (file stem, time of the first frame,
# frames). The table is `reals_pid`, and PIDZeroErrorPilot, which runs at several frame periods, has
# its period in the stem. The columns are the inputs of both instances, their outputs and their
# integrator states.
PID_STEP_PILOTS = {
    "PIDReleasedPilot": ("released", 0, 49),
    "PIDCrossingPilot": ("crossing", 8, 49),
    "PIDFourSwitchesPilot": ("four_switches", 0, 97),
    "PIDZeroErrorPilot": ("zero_error.period-{}", 0, 11),
}
PID_STEP_COLUMNS = [
    ("u_s", "controller.u_s"), ("u_m", "controller.u_m"), ("trigger", "resettable.trigger"),
    ("y", "controller.y"), ("y_resettable", "resettable.y"),
    ("x_i", "controller.I.y"), ("x_i_resettable", "resettable.I.y"),
]


def held_input_main(pilot, result, output, tolerance, period):
    with open(result, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    data = [(float(row[0]), row) for row in rows[1:]]
    if pilot in PID_STEP_PILOTS:
        slug, columns = "reals_pid", PID_STEP_COLUMNS
        stem, start, frames = PID_STEP_PILOTS[pilot]
        stem = stem.format(period)
    else:
        slug, stem, columns = HELD_INPUT_PILOTS[pilot]
        start, frames = 0, FRAMES
    index = [0] + [header.index(source) for _, source in columns]
    lines = []
    for k in range(frames):
        frame = start + k * float(period)
        near = [row for time, row in data if abs(time - frame) <= WINDOW]
        if not near:
            raise SystemExit("{}: no row within {} s of t = {}".format(pilot, WINDOW, frame))
        values = [float(near[-1][i]) for i in index]
        if not all(math.isfinite(value) for value in values):
            raise SystemExit("{}: a value that is not finite at t = {}".format(pilot, frame))
        lines.append(" ".join(repr(value) for value in [frame] + values))
    text = "#1\n# columns: time row_time {}\ndouble openmodelica_{}_{}({},{})\n{}\n".format(
        " ".join(column for column, _ in columns), slug, re.sub("[.-]", "_", stem), frames,
        len(columns) + 2, "\n".join(lines))
    path = os.path.join(output, "{}.tol-{}.canonical.csv".format(stem, tolerance))
    with open(path, "w", newline="\n") as handle:
        handle.write(text)


def main(pilot, result, output):
    if pilot in STAGE_FRAME_PILOTS:
        stage_frames_main(pilot, result, output)
        return
    if pilot == "StagePilot":
        stage_main(pilot, result, output)
        return
    if pilot in PULSE_PILOTS:
        pulse_main(pilot, result, output)
        return
    with open(result, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    data = [(float(row[0]), row) for row in rows[1:]]
    for slug, stem, columns in PILOTS[pilot]:
        index = [header.index(source) for _, source in columns]
        lines = []
        for k in range(FRAMES):
            near = [row for time, row in data if abs(time - k) <= WINDOW]
            if not near:
                raise SystemExit("{}: no row within {} s of t = {}".format(pilot, WINDOW, k))
            if k == 0 and any([row[i] for i in index] != [near[-1][i] for i in index]
                              for row in near):
                raise SystemExit("{}: {} changes during the initial instant".format(pilot, stem))
            values = [repr(float(near[-1][i])) for i in index]
            lines.append(" ".join([repr(float(k))] + values))
        name = "openmodelica_{}_{}".format(slug, stem)
        text = "#1\n# columns: time {}\ndouble {}({},{})\n{}\n".format(
            " ".join(column for column, _ in columns), name, FRAMES, len(columns) + 1,
            "\n".join(lines))
        path = os.path.join(output, "{}.canonical.csv".format(stem))
        with open(path, "w", newline="\n") as handle:
            handle.write(text)


if __name__ == "__main__":
    if len(sys.argv) == 6:
        held_input_main(*sys.argv[1:])
    else:
        main(sys.argv[1], sys.argv[2], sys.argv[3])
