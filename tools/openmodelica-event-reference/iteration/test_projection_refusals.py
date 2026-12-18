#!/usr/bin/env python3
"""The projection's refusals, on small doctored results (issue #1193).

    python3 -I tools/openmodelica-event-reference/iteration/test_projection_refusals.py

Each case writes the three runs of one pilot into a temporary directory, as run_pilots.sh leaves
them, with one thing wrong, and checks that canonicalize.py's `project` stops with a message and
writes no table for any solver. Other cases check the stop of the pilot whose run must not
settle, and that a row just after a frame is reported and not read. No OpenModelica run is needed,
and no gate runs this file.
"""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest

# Loading canonicalize.py writes no bytecode beside it.
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location(
    "canonicalize", os.path.join(HERE, "canonicalize.py"))
canonicalize = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(canonicalize)

SOLVERS = canonicalize.SOLVERS
PILOT = "LatchSampleFallPilot"
STEM, _, COLUMNS = canonicalize.PILOTS[PILOT]
LOOP = "PreNotLoopPilot"
LOOP_STEM = canonicalize.PILOTS[LOOP][0]

FINISHED_LOG = """record SimulationResult
    messages = "LOG_SUCCESS       | info    | The simulation finished successfully.
",
end SimulationResult;
"""

STOPPED_LOG = """record SimulationResult
    resultFile = "",
    messages = "Simulation execution failed for model: PreNotLoopPilot
LOG_ASSERT        | debug   | Simulation terminated due to too many, i.e. 20, event iterations.
LOG_ASSERT        | info    | simulation terminated by an assertion at initialization
",
end SimulationResult;
"""


def result(header=None, times=None, value=None):
    """A result as OpenModelica writes it: a quoted header, a row every second and one at 9.3 s.

    `value(time, column)` gives each cell; by default the column's index.
    """
    header = list(header or ["time"] + COLUMNS)
    times = times if times is not None else [float(k) for k in range(10)] + [9.3]
    value = value or (lambda time, column: str(header.index(column)))
    lines = [",".join('"{}"'.format(column) for column in header)]
    for time in times:
        cells = [str(time)] + [value(time, column) for column in header[1:]]
        lines.append(",".join(cells))
    return "\n".join(lines) + "\n"


class Projection(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = temp.name

    def write(self, name, text):
        with open(os.path.join(self.directory, name), "w", encoding="utf-8",
                  newline="\n") as handle:
            handle.write(text)

    def runs(self, raw=None, logs=None):
        """Three runs of PILOT; `raw` and `logs` replace the result or the log of a solver."""
        raw = raw or {}
        logs = logs or {}
        for solver in SOLVERS:
            self.write("{}.{}.run.log".format(STEM, solver), logs.get(solver, FINISHED_LOG))
            if raw.get(solver, "") is not None:
                self.write("{}.{}.raw.csv".format(STEM, solver), raw.get(solver, result()))

    def written(self):
        return sorted(name for name in os.listdir(self.directory)
                      if name.endswith((".canonical.csv", ".solvers.csv")))

    def project(self, name=PILOT):
        """Run `project`, returning what it wrote on standard error."""
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            canonicalize.project(name, self.directory)
        return stderr.getvalue()

    def refused(self, fragment, name=PILOT):
        with self.assertRaises(SystemExit) as stop:
            self.project(name)
        self.assertIn(fragment, str(stop.exception.code))
        self.assertEqual(self.written(), [], "a refused projection wrote a table")

    def test_sound_runs_project_into_three_tables_and_an_agreement(self):
        self.runs()
        self.assertEqual(self.project(), "")
        self.assertEqual(self.written(), sorted(
            ["{}.{}.canonical.csv".format(STEM, solver) for solver in SOLVERS]
            + ["{}.solvers.csv".format(STEM)]))
        with open(os.path.join(self.directory, "{}.cvode.canonical.csv".format(STEM)),
                  encoding="utf-8") as handle:
            lines = handle.read().splitlines()
        self.assertEqual(lines[:3], [
            "#1", "# columns: time " + " ".join(COLUMNS),
            "double openmodelica_event_iteration_{}_cvode(10,{})".format(STEM, len(COLUMNS) + 1)])
        self.assertEqual(lines[3], "0.0 " + " ".join(
            repr(float(i)) for i in range(1, len(COLUMNS) + 1)))
        self.assertEqual(len(lines), 13)

    def test_a_column_that_differs_between_solvers_is_marked(self):
        changed = result(value=lambda time, column: "1" if column == COLUMNS[0] else "0")
        self.runs(raw={"euler": changed, "cvode": result(value=lambda t, c: "0"),
                       "dassl": result(value=lambda t, c: "0")})
        self.project()
        with open(os.path.join(self.directory, "{}.solvers.csv".format(STEM)),
                  encoding="utf-8") as handle:
            rows = handle.read().splitlines()
        self.assertEqual(rows[0], "column,agreement")
        self.assertEqual(rows[1], "{},differs".format(COLUMNS[0]))
        self.assertTrue(all(row.endswith(",same") for row in rows[2:]))

    def test_a_non_finite_value_at_a_frame_is_refused(self):
        for bad in ("nan", "inf", "-inf", "NaN", "true", ""):
            with self.subTest(bad=bad):
                doctored = result(value=lambda time, column: bad if time == 4.0 else "0")
                self.runs(raw={solver: doctored for solver in SOLVERS})
                self.refused("not a finite number")

    def test_a_non_finite_time_is_refused(self):
        self.runs(raw={"cvode": result(times=[float(k) for k in range(10)] + [float("nan")])})
        self.refused("the time on line 12")

    def test_a_run_cut_short_before_a_nan_time_is_refused(self):
        # A run truncated at 8 s whose last row has a NaN time.
        times = [float(k) for k in range(9)] + [float("nan")]
        self.runs(raw={"dassl": result(times=times)})
        self.refused("not a finite number")

    def test_a_run_that_ends_on_the_last_frame_is_refused(self):
        self.runs(raw={"euler": result(times=[float(k) for k in range(10)])})
        self.refused("not past the last frame")

    def test_a_run_that_ends_within_the_window_of_the_last_frame_is_refused(self):
        self.runs(raw={"euler": result(times=[float(k) for k in range(10)] + [9.0000005])})
        self.refused("not past the last frame")

    def test_a_first_column_other_than_time_is_refused(self):
        self.runs(raw={"cvode": result(header=["Time"] + COLUMNS)})
        self.refused("not 'time'")

    def test_a_repeated_column_name_is_refused(self):
        self.runs(raw={"dassl": result(header=["time"] + COLUMNS + [COLUMNS[0]])})
        self.refused("more than once")

    def test_a_missing_column_is_refused(self):
        self.runs(raw={"euler": result(header=["time"] + COLUMNS[1:])})
        self.refused("no column " + COLUMNS[0])

    def test_a_row_of_the_wrong_length_is_refused(self):
        self.runs(raw={"cvode": result() + "9.4,0\n"})
        self.refused("cells, the header")

    def test_a_time_earlier_than_the_row_before_is_refused(self):
        times = [0.0, 1.0, 3.0, 2.0] + [float(k) for k in range(4, 10)] + [9.3]
        self.runs(raw={"cvode": result(times=times)})
        self.refused("earlier than the line before")

    def test_a_frame_without_a_row_is_refused(self):
        times = [float(k) for k in range(10) if k != 5] + [9.3]
        self.runs(raw={"dassl": result(times=times)})
        self.refused("no row within")

    def test_an_empty_result_is_refused(self):
        self.runs(raw={"cvode": ""})
        self.refused("the result is empty")

    def test_a_result_without_rows_is_refused(self):
        self.runs(raw={"cvode": result(times=[])})
        self.refused("has no rows")

    def test_a_result_that_is_not_text_is_refused(self):
        self.runs()
        with open(os.path.join(self.directory, "{}.euler.raw.csv".format(STEM)), "wb") as handle:
            handle.write(b'"time"\n\xff\xfe\n')
        self.refused("is not a CSV text")

    def test_a_log_that_does_not_say_finished_is_refused(self):
        self.runs(logs={"dassl": STOPPED_LOG})
        self.refused("does not say the simulation finished")

    def test_a_missing_result_is_refused(self):
        self.runs(raw={"euler": None})
        self.refused("no result")

    def test_a_missing_log_is_refused(self):
        self.runs()
        os.remove(os.path.join(self.directory, "{}.cvode.run.log".format(STEM)))
        self.refused("no log")

    def test_a_later_solver_failing_leaves_no_earlier_solver_table(self):
        self.runs(raw={"euler": result(header=["time"] + COLUMNS[1:])})
        self.refused("under euler")
        self.assertFalse(os.path.exists(
            os.path.join(self.directory, "{}.cvode.canonical.csv".format(STEM))))

    def test_a_row_just_after_a_frame_is_reported_and_not_read(self):
        times = [0.0, 1.0, 2.0, 2.0005, 3.0] + [float(k) for k in range(4, 10)] + [9.3]
        # The late row carries values no frame may read.
        self.runs(raw={"cvode": result(
            times=times, value=lambda time, column: "42" if time == 2.0005 else "0")})
        note = self.project()
        self.assertIn("after the frame t = 2 s", note)
        self.assertIn("2.0005", note)
        with open(os.path.join(self.directory, "{}.cvode.canonical.csv".format(STEM)),
                  encoding="utf-8") as handle:
            self.assertNotIn("42.0", handle.read())

    def test_a_row_a_tenth_of_a_second_after_a_frame_is_not_reported(self):
        times = sorted([float(k) for k in range(10)] + [k + 0.1 for k in range(10)] + [9.3])
        self.runs(raw={solver: result(times=times) for solver in SOLVERS})
        self.assertEqual(self.project(), "")


class Stop(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = temp.name

    def logs(self, text, solver=None):
        """The loop pilot's three logs, STOPPED_LOG but for `solver`, which gets `text`."""
        for each in SOLVERS:
            path = os.path.join(self.directory, "{}.{}.run.log".format(LOOP_STEM, each))
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                handle.write(text if each == solver else STOPPED_LOG)

    def refused(self, fragment):
        with self.assertRaises(SystemExit) as stop:
            canonicalize.project(LOOP, self.directory)
        self.assertIn(fragment, str(stop.exception.code))

    def test_a_stop_at_the_limit_at_initialization_under_every_solver_passes(self):
        self.logs(STOPPED_LOG)
        canonicalize.project(LOOP, self.directory)
        self.assertEqual(sorted(os.listdir(self.directory)), sorted(
            "{}.{}.run.log".format(LOOP_STEM, solver) for solver in SOLVERS))

    def test_a_stop_after_initialization_is_refused(self):
        self.logs(STOPPED_LOG.replace("at initialization", "during simulation"), "dassl")
        self.refused("at initialization")

    def test_another_count_of_event_iterations_is_refused(self):
        self.logs(STOPPED_LOG.replace("i.e. 20,", "i.e. 200,"), "euler")
        self.refused("i.e. 20, event iterations.")

    def test_a_failure_of_another_model_is_refused(self):
        self.logs(STOPPED_LOG.replace("model: PreNotLoopPilot", "model: OtherPilot"), "cvode")
        self.refused("Simulation execution failed for model: PreNotLoopPilot")

    def test_a_log_that_says_finished_is_refused(self):
        self.logs(STOPPED_LOG + FINISHED_LOG, "cvode")
        self.refused("the simulation finished")

    def test_a_kept_result_is_refused(self):
        self.logs(STOPPED_LOG)
        with open(os.path.join(self.directory, "{}.euler.raw.csv".format(LOOP_STEM)), "w",
                  encoding="utf-8") as handle:
            handle.write('"time"\n0\n')
        self.refused("exists, but the run stopped")


if __name__ == "__main__":
    unittest.main()
