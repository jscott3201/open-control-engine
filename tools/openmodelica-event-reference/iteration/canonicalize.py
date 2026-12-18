#!/usr/bin/env python3
"""Project the event-iteration pilots' OpenModelica results onto their frames (issue #1193).

    python3 -I canonicalize.py pilots
    python3 -I canonicalize.py stem <PilotName>
    python3 -I canonicalize.py sources <PilotName>
    python3 -I canonicalize.py project <PilotName> <directory>

The pilots are the models of docs/design/event-iteration.md section 13 beside this script.
run_pilots.sh runs each from 0 to 9.3 s under cvode, dassl and euler (simulate.mos) and writes,
into one directory, `<stem>.<solver>.run.log` (omc's output) and, when the simulation finished,
`<stem>.<solver>.raw.csv` (the result as OpenModelica wrote it). OpenModelica writes a row every
0.1 s and two rows at every event, before and after.

The frames are 0, 1, ..., 9 s: the instants of the 2 s samples (0, 2, 4, 6 and 8 s) and the
instants midway between them (1, 3, 5, 7 and 9 s). A frame's row is the last row within 1e-6 s
of it, the values after any event iteration at the instant, the first frame included, as
../events/canonicalize.py takes the pulse-event pilots. The run's last row is never a frame's:
the script stops if it is within 1e-6 s of 9 s or earlier, so a run that ended on a frame could
not have its last row (in which every fall at the instant has already fired) read as the frame.
It stops too if a frame has no row or a column is missing.

`pilots` prints every pilot's name, one per line, in run order. `stem` prints the stem of a
pilot's files. `sources` prints the Buildings sources the pilot instantiates, one path per line,
relative to the library checkout. `project` checks the three runs' logs and, for a pilot with a
table, reads the three raw results from the directory and writes beside them, per solver,
`<stem>.<solver>.canonical.csv`: a Modelica `#1` text table of the time and the pilot's observed
result columns, every value as Python's `repr` of OpenModelica's printed number (Booleans as 1.0
and 0.0). It also writes `<stem>.solvers.csv`, which says for each column whether the three
solvers give the same value at every frame (`same`) or not (`differs`): a column that differs
depends on the tool and is compared with nothing (the note's section 10). A pilot without a table
(PreNotLoopPilot) is expected to stop at OpenModelica's limit of event iterations: `project`
checks that each of its three logs says so and that none says the simulation finished.
Nothing here knows an expected value.
"""

import csv
import os
import sys

FRAMES = 10
WINDOW = 1e-6
SOLVERS = ("cvode", "dassl", "euler")
FINISHED = "The simulation finished successfully"
TOO_MANY = "Simulation terminated due to too many"
ITERATIONS = "event iterations"

CDL = "Buildings/Controls/OBC/CDL/"


def sources(*names):
    """Buildings source paths, given relative to Buildings/Controls/OBC/CDL/."""
    return [CDL + name + ".mo" for name in names]


SAMPLED_BEHIND_PRE_SOURCES = sources(
    "Logical/Sources/SampleTrigger", "Logical/Sources/Constant", "Integers/OnCounter",
    "Logical/Toggle", "Logical/Pre", "Conversions/BooleanToReal", "Discrete/Sampler",
    "Discrete/ZeroOrderHold", "Discrete/TriggeredSampler", "Logical/FallingEdge",
    "Logical/TrueDelay", "Logical/Latch")
SAMPLED_BEHIND_PRE_COLUMNS = [
    "s2.y", "tog.y", "preTog.y", "samTog.y", "samPreTog.y", "zohTog.y", "trsPreTog.y", "preS.y",
    "fePreS.y", "cFePreS.y", "delPreS.y", "latPreS.y"]

# Pilot -> (file stem, Buildings sources it instantiates, observed result columns). Columns are
# OpenModelica's result names; a pilot whose run is expected to stop has None.
PILOTS = {
    "SampleFallPilot": ("sample_fall", sources(
        "Logical/Sources/SampleTrigger", "Logical/Sources/Constant", "Logical/Timer",
        "Logical/TrueDelay", "Logical/Latch", "Logical/Toggle", "Logical/Not",
        "Logical/FallingEdge", "Logical/Change", "Integers/OnCounter"), [
            "s2.y", "timS.passed", "timS.y", "delS.y", "latS.y", "togS.y", "notS2.y", "cNot.y",
            "feS.y", "cFeS.y", "chS.y", "cChS.y"]),
    "PreSampleFallPilot": ("pre_sample_fall", sources(
        "Logical/Sources/SampleTrigger", "Logical/Sources/Constant", "Logical/Pre",
        "Integers/OnCounter", "Logical/Timer", "Logical/TrueDelay", "Logical/FallingEdge"), [
            "s2.y", "preS.y", "cPreS.y", "timPreS.passed", "timPreS.y", "delPreS.y", "fePreS.y",
            "cFePreS.y"]),
    "LatchSampleFallPilot": ("latch_sample_fall", sources(
        "Logical/Sources/SampleTrigger", "Logical/Sources/Constant", "Logical/Not",
        "Logical/Latch", "Integers/OnCounter"), [
            "s2.y", "notS2.y", "latS.y", "cLatS.y"]),
    "EventIterationPilot": ("event_iteration", sources(
        "Logical/Sources/SampleTrigger", "Logical/Sources/Constant", "Logical/Sources/Pulse",
        "Integers/OnCounter", "Logical/Timer", "Logical/TrueDelay", "Logical/TrueFalseHold",
        "Logical/Latch", "Logical/Toggle", "Discrete/TriggeredSampler", "Logical/Not",
        "Logical/Change", "Logical/Pre", "Logical/Edge", "Logical/FallingEdge",
        "Discrete/ZeroOrderHold", "Discrete/Sampler", "Discrete/UnitDelay",
        "Conversions/BooleanToReal", "Integers/Sources/Constant", "Integers/Change",
        "Reals/Sources/Constant", "Reals/IntegratorWithReset", "Logical/And", "Logical/Or"), [
            "s2.y", "cSh.y", "x.y",
            # A. Readers fed directly by s2.
            "timS.passed", "timS.y", "delS.y", "tfhS.y", "latS.y", "togS.y", "trsNotS.y",
            # B. The same readers fed by Change(x).
            "chX.y", "timP.passed", "delP.y", "latTimP.y", "latDelP.y",
            # C. Stages behind s2.
            "preS.y", "cPreS.y", "cChS.y", "cEdS.y", "cFeS.y", "timPreS.passed",
            # D. ZeroOrderHold, Sampler and UnitDelay on 10 + 10 t.
            "zoh.y", "sam.y", "uni.y",
            # A Sampler on BooleanToReal(time >= 4), and one behind a Pre of it.
            "samB.y", "samPreB.y",
            # F. The first instant.
            "ich.y", "ich.up", "cIchY.y", "cIchUp.y", "preT.y", "cPreT.y", "latPreT.y", "chT.y",
            "cChT.y",
            # G. A reset, and a sampler fired by the same trigger.
            "integ.y", "capI.y",
            # H and I. A firing seen in its own iteration; two rises in one instant.
            "latH.y", "cH.y", "cI.y"]),
    "SampledBehindPrePilot": (
        "sampled_behind_pre", SAMPLED_BEHIND_PRE_SOURCES,
        SAMPLED_BEHIND_PRE_COLUMNS + ["cSh.y"]),
    "SampledBehindPreTimerPilot": (
        "sampled_behind_pre_timer", SAMPLED_BEHIND_PRE_SOURCES + sources("Logical/Timer"),
        SAMPLED_BEHIND_PRE_COLUMNS + ["timPreS.passed", "cSh.y"]),
    "SampledBehindPreCrossingPilot": (
        "sampled_behind_pre_crossing", SAMPLED_BEHIND_PRE_SOURCES,
        SAMPLED_BEHIND_PRE_COLUMNS + ["cCrossing.y"]),
    "SampledBehindPreCrossingTimerPilot": (
        "sampled_behind_pre_crossing_timer", SAMPLED_BEHIND_PRE_SOURCES + sources("Logical/Timer"),
        SAMPLED_BEHIND_PRE_COLUMNS + ["timPreS.passed", "cCrossing.y"]),
    "FirstInstantPilot": ("first_instant", sources(
        "Logical/Sources/Constant", "Integers/Sources/Constant", "Integers/Change",
        "Integers/OnCounter", "Logical/Pre", "Logical/Latch", "Logical/Change"), [
            "ich.y", "ich.up", "ich.down", "cIchY.y", "cIchUp.y", "preT.y", "cPreT.y",
            "latPreT.y", "chT.y", "cChT.y"]),
    "ResetPassPilot": ("reset_pass", sources(
        "Logical/Sources/Pulse", "Logical/Change", "Reals/Sources/Constant",
        "Reals/IntegratorWithReset", "Discrete/TriggeredSampler"), [
            "x.y", "chX.y", "integ.y", "capI.y"]),
    "PassVisibilityPilot": ("pass_visibility", sources(
        "Logical/Sources/Constant", "Logical/Sources/Pulse", "Logical/Change", "Logical/Latch",
        "Logical/And", "Integers/OnCounter", "Logical/Pre", "Logical/Or"), [
            "x.y", "chX.y", "latH.y", "andH.y", "cH.y", "preOnce.y", "preTwice.y", "orI.y",
            "cI.y"]),
    "PreNotLoopPilot": ("pre_not_loop", sources("Logical/Pre", "Logical/Not"), None),
}


def pilot(name):
    if name not in PILOTS:
        raise SystemExit("unknown pilot {!r}; `pilots` lists them".format(name))
    return PILOTS[name]


def read_log(directory, stem, solver):
    path = os.path.join(directory, "{}.{}.run.log".format(stem, solver))
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read()


def check_stop(name, directory, stem):
    """A pilot without a table must stop at the event-iteration limit under every solver."""
    for solver in SOLVERS:
        log = read_log(directory, stem, solver)
        if FINISHED in log:
            raise SystemExit("{} under {}: the simulation finished; it was expected to stop at "
                             "the limit of event iterations".format(name, solver))
        if TOO_MANY not in log or ITERATIONS not in log:
            raise SystemExit("{} under {}: the log does not say the run stopped at the limit of "
                             "event iterations".format(name, solver))
        raw = os.path.join(directory, "{}.{}.raw.csv".format(stem, solver))
        if os.path.exists(raw):
            raise SystemExit("{} under {}: {} exists, but the run stopped".format(
                name, solver, raw))


def frame_rows(name, solver, path, columns):
    """The rows of frames 0 to 9 s of one result, each reduced to the columns' values."""
    with open(path, newline="") as handle:
        rows = list(csv.reader(handle))
    header = rows[0]
    missing = [column for column in columns if column not in header]
    if missing:
        raise SystemExit("{} under {}: no column {}".format(name, solver, ", ".join(missing)))
    data = [(float(row[0]), row) for row in rows[1:]]
    if not data:
        raise SystemExit("{} under {}: the result has no rows".format(name, solver))
    last = data[-1][0]
    if last <= FRAMES - 1 + WINDOW:
        raise SystemExit("{} under {}: the run ends at {} s, not past the last frame; its last "
                         "row would be read as a frame".format(name, solver, last))
    index = [header.index(column) for column in columns]
    frames = []
    for k in range(FRAMES):
        near = [row for time, row in data if abs(time - k) <= WINDOW]
        if not near:
            raise SystemExit("{} under {}: no row within {} s of t = {}".format(
                name, solver, WINDOW, k))
        frames.append([repr(float(near[-1][i])) for i in index])
    return frames


def project(name, directory):
    stem, _, columns = pilot(name)
    if columns is None:
        check_stop(name, directory, stem)
        return
    tables = {}
    for solver in SOLVERS:
        log = read_log(directory, stem, solver)
        if FINISHED not in log:
            raise SystemExit("{} under {}: the log does not say the simulation finished".format(
                name, solver))
        raw = os.path.join(directory, "{}.{}.raw.csv".format(stem, solver))
        frames = frame_rows(name, solver, raw, columns)
        tables[solver] = frames
        lines = [" ".join([repr(float(k))] + values) for k, values in enumerate(frames)]
        name_of_table = "openmodelica_event_iteration_{}_{}".format(stem, solver)
        text = "#1\n# columns: time {}\ndouble {}({},{})\n{}\n".format(
            " ".join(columns), name_of_table, FRAMES, len(columns) + 1, "\n".join(lines))
        path = os.path.join(directory, "{}.{}.canonical.csv".format(stem, solver))
        with open(path, "w", newline="\n") as handle:
            handle.write(text)
    agreement = ["column,agreement"]
    for i, column in enumerate(columns):
        same = all(tables[solver][k][i] == tables[SOLVERS[0]][k][i]
                   for solver in SOLVERS for k in range(FRAMES))
        agreement.append("{},{}".format(column, "same" if same else "differs"))
    path = os.path.join(directory, "{}.solvers.csv".format(stem))
    with open(path, "w", newline="\n") as handle:
        handle.write("\n".join(agreement) + "\n")


def main(argv):
    if argv[1:] == ["pilots"]:
        print("\n".join(PILOTS))
    elif len(argv) == 3 and argv[1] == "stem":
        print(pilot(argv[2])[0])
    elif len(argv) == 3 and argv[1] == "sources":
        print("\n".join(pilot(argv[2])[1]))
    elif len(argv) == 4 and argv[1] == "project":
        project(argv[2], argv[3])
    else:
        raise SystemExit(__doc__.split("\n\n")[1])


if __name__ == "__main__":
    main(sys.argv)
