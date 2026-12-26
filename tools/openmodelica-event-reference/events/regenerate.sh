#!/bin/sh
# Run the five event-trigger pilots in the pinned OpenModelica container and write their evidence
# under crates/oce-conformance/tests/fixtures/open_modelica/<family>_<class>/ (issue #670).
#
#   docker pull "$IMAGE"                              # once, by digest, with network
#   sh regenerate.sh <buildings checkout> <msl checkout>
#
# <buildings checkout> is lbl-srg/modelica-buildings and <msl checkout>
# OpenModelica/OpenModelica-ModelicaStandardLibrary at the commits every other OpenModelica case
# of the repository uses; both are checked by their git tree hash and must be clean. A shallow
# fetch of each commit is enough:
#
#   git init -q b && git -C b fetch -q --depth 1 \
#     https://github.com/lbl-srg/modelica-buildings.git a131864e4c4df22ebcd52bb8da439de0087ac365 \
#     && git -C b checkout -q FETCH_HEAD
#
# Each pilot runs in its own container: no network, the host user, 4 CPUs and 4 GB, both
# libraries and the pilots read-only, simulate.mos with @PILOT@ replaced by the pilot's name.
# For each pilot the script writes, beside the class's other files: the result as OpenModelica
# wrote it (<name>.raw.csv), the canonical tables canonicalize.py projects from it, omc's output
# (run.log) and provenance.json; the two extra pilots of a class (OnCounterChangePilot,
# IntegratorWithResetRampPilot) prefix their log and record with their scenario's name. With a
# third argument `pulses` it runs only the pulse-event pilots of issue #800 (PulseConsumersPilot,
# SampleTriggerPilot, SampleTriggerOffGridPilot, and from the review of GitHub #805
# InitNegatedPilot, InitMixturesPilot, their off-grid copies, LatchClearPilot and
# MixedFallbackPilot, from issue #810 ClearRisePilot, and from issue #835
# SampleTriggerNegativeStartPilot, SampleTriggerNegativeStartShiftedPilot and
# SampleTriggerNegativeStartOffGridPilot, which start before t = 0) into
# pulse_events/, with simulate_pulses.mos. With `stage` it runs only StagePilot (issue #874:
# CDL.Integers.Stage at holdDuration = 0 and above, twenty frames) into integers_stage/, with
# simulate_stage.mos. With `stage-off-grid` it runs only StageOffGridPilot (issue #874: holds of
# 0.3, 0.5, 1.5 and 2.5 s at thirty 1 s frames) and StageTenthFramePilot (issue #883: holds of one,
# three and ten frames at two hundred 0.1 s frames) into integers_stage/, with
# simulate_stage_off_grid.mos, each with a table of every firing of the block's `when`. With
# `held-inputs` it runs only the pilots of issue #1215, for the classes that hold their input between
# frames other than the two PID classes, with simulate_held_inputs.mos: DerivativePilot,
# LimitSlewRatePilot and RampPilot at solver tolerances 1e-6, 1e-8, 1e-10 and 1e-12,
# MovingAveragePilot, TimerAccumulatingPilot and IntegratorWithResetRampPilot at 1e-6 and 1e-12, each
# into its class's directory as held_input.*: a canonical table and a log per tolerance, the raw
# result of the tightest, and one record that also binds the raw results it does not keep. The table
# of the largest differences, held_input.sweep.csv, is not written here: open_modelica_held_inputs.rs
# writes it, because it needs the engine. SampledIntegrandPilot runs with them at 1e-12, as a
# reference only. With `pid-step` it runs only the pilots of the two PID classes on held inputs
# (issue #1216), with simulate_pid_step.mos, into reals_pid/, each at the four tolerances:
# PIDReleasedPilot and PIDCrossingPilot with a row every 0.25 s, PIDFourSwitchesPilot with one every
# 0.5 s, and PIDZeroErrorPilot at frame periods of 0.25, 5, 20, 60 and 900 s. The files are those of
# `held-inputs`, and the logs hold the solver's step count. The expected values, *.reference.csv,
# are written first, by tools/pid-held-input-step/pilots.py and without the container. The two
# pid_step.*.csv come from the test.
# In these two modes every line of a log is checked against the text of a whole one, the template's
# .log, with the solver's counts left out. In every mode a log that is not whole, or that differs
# from the committed one although the result is the same, stops the script: it is copied beside the
# expected one into a new folder that the message names, and the committed file stays.
# No test runs this script; the tests read those files.
# Docker images and libraries are left as they are.
set -eu

IMAGE='openmodelica/openmodelica@sha256:ac9a0223e69b8055d444b42f58ccb9680342b56848c68b81385bf83d7c0ba824'
BUILDINGS_COMMIT='a131864e4c4df22ebcd52bb8da439de0087ac365'
BUILDINGS_TREE='a2f4b04c59bdaac9c3fb64a7cda8c532a5fcae09'
MODELICA_COMMIT='7a4bf7de77a3986e8eb1e88cbb515d646f78f834'
MODELICA_TREE='43d7d8fc1a991358e9e5e91976e27cdc4280173f'
SETTINGS='cvode, tolerance 1e-6, 0 to 10 s, output every 1 s'
PROJECTION='at each frame instant 0 to 9 s, the last row within 1e-6 s of it'
COMMAND='docker run --rm --pull=never --network none --memory 4g --cpus 4 --user <host-uid>:<host-gid> -e HOME=/work -v <buildings>:/libs/buildings:ro -v <msl>:/libs/msl:ro -v tools/openmodelica-event-reference/events:/scripts:ro -v <run directory>:/work -w /work <image> omc /work/run.mos'

if [ "$#" -ne 2 ] && { [ "$#" -ne 3 ] || { [ "$3" != pulses ] && [ "$3" != stage ] \
  && [ "$3" != stage-off-grid ] && [ "$3" != held-inputs ] && [ "$3" != pid-step ]; }; }; then
  echo 'usage: sh regenerate.sh BUILDINGS_CHECKOUT MSL_CHECKOUT [pulses|stage|stage-off-grid|held-inputs|pid-step]' >&2
  exit 2
fi
ONLY="${3:-}"
BUILDINGS=$(CDPATH= cd -- "$1" && pwd)
MODELICA=$(CDPATH= cd -- "$2" && pwd)
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../../.." && pwd)
FIXTURES="$REPO/crates/oce-conformance/tests/fixtures/open_modelica"
test "$(git -C "$BUILDINGS" rev-parse HEAD)" = "$BUILDINGS_COMMIT"
test "$(git -C "$BUILDINGS" rev-parse 'HEAD^{tree}')" = "$BUILDINGS_TREE"
test "$(git -C "$MODELICA" rev-parse HEAD)" = "$MODELICA_COMMIT"
test "$(git -C "$MODELICA" rev-parse 'HEAD^{tree}')" = "$MODELICA_TREE"
test -z "$(git -C "$BUILDINGS" status --porcelain)"
test -z "$(git -C "$MODELICA" status --porcelain)"
docker image inspect "$IMAGE" --format '{{json .RepoDigests}}' | grep -Fq "${IMAGE#*@}"
OMC_VERSION=$(docker run --rm --pull=never --network none "$IMAGE" omc --version)
ARCHITECTURE=$(docker image inspect "$IMAGE" --format '{{.Architecture}}')

sha() { shasum -a 256 "$1" | cut -d' ' -f1; }

# odd_log LOG WHY EXPECTED...: stop at a log that is not the expected one. Copy it, and beside it each
# EXPECTED file there is, into a new folder, and name the folder. No file of the repository is changed.
odd_log() {
  odd=$1; why=$2
  shift 2
  kept=$(mktemp -d "${TMPDIR:-/tmp}/odd-run-log.XXXXXX")
  cp "$odd" "$kept/odd.run.log"
  for expected in "$@"; do
    if [ -f "$expected" ]; then
      cp "$expected" "$kept/expected.$(basename "$expected")"
    fi
  done
  echo "$pilot: $why. Nothing was written over. Keep both logs, in $kept" >&2
  exit 1
}

# take_log LOG COMMITTED RESULT COMMITTED_RESULT: put LOG in the place of COMMITTED, unless the run
# has the committed result with another log. If the change is meant, remove COMMITTED first.
take_log() {
  if [ -f "$2" ] && cmp -s "$3" "$4" && ! cmp -s "$1" "$2"; then
    odd_log "$1" 'the same result as the committed one, with another log' "$2"
  fi
  cp "$1" "$2"
}

# run_pilot PILOT DIRECTORY RAW CLASS SOURCE PREFIX STEM...: run PILOT, write its result as
# <RAW>.raw.csv, its log as <PREFIX>run.log and its record as <PREFIX>provenance.json under
# DIRECTORY, beside the canonical tables <STEM>.canonical.csv that canonicalize.py writes.
run_pilot() {
  pilot=$1; slug=$2; raw=$3; class=$4; source=$5; prefix=$6
  shift 6
  out="$FIXTURES/$slug"
  mkdir -p "$out"
  work=$(mktemp -d)
  sed "s/@PILOT@/$pilot/g" "$HERE/simulate.mos" > "$work/run.mos"
  docker run --rm --pull=never --network none --memory 4g --cpus 4 \
    --user "$(id -u):$(id -g)" -e HOME=/work \
    -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
    -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 \
    || odd_log "$work/omc.log" "omc ended with status $?" "$out/${prefix}run.log"
  # omc reports its compile and simulation times; they vary run to run, so the committed log
  # drops them and a regenerated log is byte-identical.
  grep -v '^    time[A-Za-z]* = ' "$work/omc.log" > "$work/run.log"
  grep -q 'The simulation finished successfully' "$work/run.log" \
    || odd_log "$work/run.log" 'the simulation did not finish' "$out/${prefix}run.log"
  take_log "$work/run.log" "$out/${prefix}run.log" "$work/${pilot}_res.csv" "$out/$raw.raw.csv"
  cp "$work/${pilot}_res.csv" "$out/$raw.raw.csv"
  rm -rf "$work"
  python3 -I "$HERE/canonicalize.py" "$pilot" "$out/$raw.raw.csv" "$out"
  tables=''
  also=''
  if [ -n "${ALSO:-}" ]; then
    also="
  \"also_source\": \"$ALSO\",
  \"also_source_sha256\": \"$(sha "$BUILDINGS/$ALSO")\","
  fi
  for stem in "$@"; do
    tables="$tables
  \"${stem}_sha256\": \"$(sha "$out/$stem.canonical.csv")\","
  done
  cat > "$out/${prefix}provenance.json" <<JSON
{
  "class": "$class",
  "pilot": "tools/openmodelica-event-reference/events/$pilot.mo",
  "pilot_sha256": "$(sha "$HERE/$pilot.mo")",
  "simulate_template_sha256": "$(sha "$HERE/simulate.mos")",
  "image": "$IMAGE",
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_source": "$source",
  "class_source_sha256": "$(sha "$BUILDINGS/$source")",$also
  "settings": "$SETTINGS",
  "projection": "$PROJECTION",
  "command": "$COMMAND",
  "raw": "$raw.raw.csv",$tables
  "raw_sha256": "$(sha "$out/$raw.raw.csv")"
}
JSON
  echo "wrote $slug/${prefix}provenance.json"
}

# run_pulse_pilot PILOT START STEM SOURCE...: run one pulse-event pilot (issue #800) from START s
# to START + 10 s with simulate_pulses.mos, write its result, log and record under
# integers_on_counter's sibling directory pulse_events/, and the canonical table STEM.
run_pulse_pilot() {
  pilot=$1; start=$2; stem=$3
  shift 3
  out="$FIXTURES/pulse_events"
  mkdir -p "$out"
  work=$(mktemp -d)
  stop=$(python3 -I -c "import sys; print(float(sys.argv[1]) + 10)" "$start")
  sed -e "s/@PILOT@/$pilot/g" -e "s/@START@/$start/g" -e "s/@STOP@/$stop/g" \
    "$HERE/simulate_pulses.mos" > "$work/run.mos"
  docker run --rm --pull=never --network none --memory 4g --cpus 4 \
    --user "$(id -u):$(id -g)" -e HOME=/work \
    -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
    -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 \
    || odd_log "$work/omc.log" "omc ended with status $?" "$out/$stem.run.log"
  grep -v '^    time[A-Za-z]* = ' "$work/omc.log" > "$work/run.log"
  grep -q 'The simulation finished successfully' "$work/run.log" \
    || odd_log "$work/run.log" 'the simulation did not finish' "$out/$stem.run.log"
  take_log "$work/run.log" "$out/$stem.run.log" "$work/${pilot}_res.csv" "$out/$stem.raw.csv"
  cp "$work/${pilot}_res.csv" "$out/$stem.raw.csv"
  rm -rf "$work"
  python3 -I "$HERE/canonicalize.py" "$pilot" "$out/$stem.raw.csv" "$out"
  sources=''
  for source in "$@"; do
    sources="$sources
    \"$source\": \"$(sha "$BUILDINGS/$source")\","
  done
  sources="${sources%,}"
  cat > "$out/$stem.provenance.json" <<JSON
{
  "pilot": "tools/openmodelica-event-reference/events/$pilot.mo",
  "pilot_sha256": "$(sha "$HERE/$pilot.mo")",
  "simulate_template_sha256": "$(sha "$HERE/simulate_pulses.mos")",
  "image": "$IMAGE",
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_sources": {$sources
  },
  "settings": "cvode, tolerance 1e-6, $start to $stop s, output every 1 s",
  "projection": "at each frame instant $start + k s (k = 0 to 9), the last row within 1e-6 s of it",
  "command": "$COMMAND",
  "raw": "$stem.raw.csv",
  "canonical_sha256": "$(sha "$out/$stem.canonical.csv")",
  "raw_sha256": "$(sha "$out/$stem.raw.csv")"
}
JSON
  echo "wrote pulse_events/$stem.provenance.json"
}

# run_stage_pilot: run StagePilot (issue #874) from 0 to 20 s with simulate_stage.mos and write
# its result, log, canonical table and record under integers_stage/.
run_stage_pilot() {
  pilot=StagePilot
  source='Buildings/Controls/OBC/CDL/Integers/Stage.mo'
  out="$FIXTURES/integers_stage"
  mkdir -p "$out"
  work=$(mktemp -d)
  sed "s/@PILOT@/$pilot/g" "$HERE/simulate_stage.mos" > "$work/run.mos"
  docker run --rm --pull=never --network none --memory 4g --cpus 4 \
    --user "$(id -u):$(id -g)" -e HOME=/work \
    -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
    -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 \
    || odd_log "$work/omc.log" "omc ended with status $?" "$out/stage.run.log"
  grep -v '^    time[A-Za-z]* = ' "$work/omc.log" > "$work/run.log"
  grep -q 'The simulation finished successfully' "$work/run.log" \
    || odd_log "$work/run.log" 'the simulation did not finish' "$out/stage.run.log"
  take_log "$work/run.log" "$out/stage.run.log" "$work/${pilot}_res.csv" "$out/stage.raw.csv"
  cp "$work/${pilot}_res.csv" "$out/stage.raw.csv"
  rm -rf "$work"
  python3 -I "$HERE/canonicalize.py" "$pilot" "$out/stage.raw.csv" "$out"
  cat > "$out/stage.provenance.json" <<JSON
{
  "class": "CDL.Integers.Stage",
  "pilot": "tools/openmodelica-event-reference/events/$pilot.mo",
  "pilot_sha256": "$(sha "$HERE/$pilot.mo")",
  "simulate_template_sha256": "$(sha "$HERE/simulate_stage.mos")",
  "image": "$IMAGE",
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_source": "$source",
  "class_source_sha256": "$(sha "$BUILDINGS/$source")",
  "settings": "cvode, tolerance 1e-6, 0 to 20 s, output every 1 s",
  "projection": "at each frame instant 0 to 19 s, the last row within 1e-6 s of it",
  "command": "$COMMAND",
  "raw": "stage.raw.csv",
  "canonical_sha256": "$(sha "$out/stage.canonical.csv")",
  "raw_sha256": "$(sha "$out/stage.raw.csv")"
}
JSON
  echo "wrote integers_stage/stage.provenance.json"
}

# run_stage_frames_pilot PILOT STEM STOP FRAMES PERIOD: run one of the two Stage pilots whose
# hold is not tied to the frame grid (issues #874 and #883) from 0 to STOP s with
# simulate_stage_off_grid.mos, FRAMES frames PERIOD s apart, and write its result, log, canonical
# table, table of firings and record under integers_stage/ as STEM.*.
run_stage_frames_pilot() {
  pilot=$1; stem=$2; stop=$3; frames=$4; period=$5
  source='Buildings/Controls/OBC/CDL/Integers/Stage.mo'
  out="$FIXTURES/integers_stage"
  mkdir -p "$out"
  work=$(mktemp -d)
  sed -e "s/@PILOT@/$pilot/g" -e "s/@STOP@/$stop/g" -e "s/@INTERVALS@/$frames/g" \
    "$HERE/simulate_stage_off_grid.mos" > "$work/run.mos"
  docker run --rm --pull=never --network none --memory 4g --cpus 4 \
    --user "$(id -u):$(id -g)" -e HOME=/work \
    -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
    -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 \
    || odd_log "$work/omc.log" "omc ended with status $?" "$out/$stem.run.log"
  grep -v '^    time[A-Za-z]* = ' "$work/omc.log" > "$work/run.log"
  grep -q 'The simulation finished successfully' "$work/run.log" \
    || odd_log "$work/run.log" 'the simulation did not finish' "$out/$stem.run.log"
  take_log "$work/run.log" "$out/$stem.run.log" "$work/${pilot}_res.csv" "$out/$stem.raw.csv"
  cp "$work/${pilot}_res.csv" "$out/$stem.raw.csv"
  rm -rf "$work"
  python3 -I "$HERE/canonicalize.py" "$pilot" "$out/$stem.raw.csv" "$out"
  cat > "$out/$stem.provenance.json" <<JSON
{
  "class": "CDL.Integers.Stage",
  "pilot": "tools/openmodelica-event-reference/events/$pilot.mo",
  "pilot_sha256": "$(sha "$HERE/$pilot.mo")",
  "simulate_template_sha256": "$(sha "$HERE/simulate_stage_off_grid.mos")",
  "image": "$IMAGE",
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_source": "$source",
  "class_source_sha256": "$(sha "$BUILDINGS/$source")",
  "settings": "cvode, tolerance 1e-6, 0 to $stop s, output every $period s and at every event, -emit_protected",
  "projection": "at each of the $frames frame instants k * $period s, the last row within 1e-6 s of it",
  "firings": "every row of a sample-driven instance whose tNext differs from the row before",
  "command": "$COMMAND",
  "raw": "$stem.raw.csv",
  "canonical_sha256": "$(sha "$out/$stem.canonical.csv")",
  "firings_sha256": "$(sha "$out/$stem.firings.csv")",
  "raw_sha256": "$(sha "$out/$stem.raw.csv")"
}
JSON
  echo "wrote integers_stage/$stem.provenance.json"
}

# run_held_input_pilot PILOT SLUG CLASS STEM USE TOLERANCES SOURCE...: run one held-input pilot
# (issue #1215) from START s for FRAMES frames PERIOD s apart with TEMPLATE, once per tolerance of the
# space-separated TOLERANCES, loosest first, and write under SLUG, as STEM.*, each run's canonical
# table and log, the raw result of the last, and one record. USE says what the tables are for.
# MODEL is what the template of the PID pilots (issue #1216) simulates: PILOT, with its parameters.
real() { python3 -I -c 'import sys; print(float(sys.argv[1]))' "$1"; }
TEMPLATE=simulate_held_inputs.mos
START=0
FRAMES=10
PERIOD=1
MODEL=''
run_held_input_pilot() {
  pilot=$1; slug=$2; class=$3; stem=$4; use=$5; tolerances=$6
  shift 6
  tightest=${tolerances##* }
  stop=$(python3 -I -c 'import sys; print("%g" % (float(sys.argv[1]) + int(sys.argv[2]) * float(sys.argv[3])))' \
    "$START" "$FRAMES" "$PERIOD")
  out="$FIXTURES/$slug"
  mkdir -p "$out"
  canonical=''
  raws=''
  logs=''
  for tolerance in $tolerances; do
    work=$(mktemp -d)
    sed -e "s/@PILOT@/$pilot/g" -e "s/@TOLERANCE@/$tolerance/g" -e "s/@MODEL@/$MODEL/g" \
      -e "s/@FRAMES@/$FRAMES/g" -e "s/@START@/$START/g" -e "s/@STOP@/$stop/g" \
      "$HERE/$TEMPLATE" > "$work/run.mos"
    docker run --rm --pull=never --network none --memory 4g --cpus 4 \
      --user "$(id -u):$(id -g)" -e HOME=/work \
      -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
      -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 \
      || odd_log "$work/omc.log" "omc ended with status $?" "$out/$stem.tol-$tolerance.run.log"
    log="$stem.tol-$tolerance.run.log"
    table="$stem.tol-$tolerance.canonical.csv"
    # The last two patterns are the timer lines of LOG_STATS, which the PID pilots write.
    grep -v -e '^    time[A-Za-z]* = ' -e '^|[| ]* [0-9.e+-]*s ' -e '^|[| ]* timer$' \
      "$work/omc.log" > "$work/$log"
    # Every line of a whole log is in the template's .log. The solver's counts are left out of both; the
    # settings are not, nor is the tolerance that the simulation read (1e-06 for 1e-6).
    sed -e "s/@PILOT@/$pilot/g" -e "s/@TOLERANCE@/$tolerance/g" -e "s/@FRAMES@/$FRAMES/g" \
      -e "s/@START@/$(real "$START")/g" -e "s/@STOP@/$(real "$stop")/g" \
      -e "s/@READ@/$(real "$tolerance")/g" "$HERE/${TEMPLATE%.mos}.log" > "$work/whole.log"
    sed 's/^\(|[| ]*|\) *[0-9][0-9]* /\1 # /' "$work/$log" > "$work/counts-left-out.log"
    cmp -s "$work/counts-left-out.log" "$work/whole.log" \
      || odd_log "$work/$log" "a log at tolerance $tolerance that is not whole" "$work/whole.log" "$out/$log"
    python3 -I "$HERE/canonicalize.py" "$pilot" "$work/${pilot}_res.csv" "$work" "$tolerance" \
      "$PERIOD"
    take_log "$work/$log" "$out/$log" "$work/$table" "$out/$table"
    cp "$work/$table" "$out/$table"
    canonical="$canonical
    \"$tolerance\": \"$(sha "$out/$table")\","
    logs="$logs
    \"$tolerance\": \"$(sha "$out/$log")\","
    raws="$raws
    \"$tolerance\": \"$(sha "$work/${pilot}_res.csv")\","
    if [ "$tolerance" = "$tightest" ]; then
      cp "$work/${pilot}_res.csv" "$out/$stem.tol-$tolerance.raw.csv"
    fi
    rm -rf "$work"
  done
  sources=''
  for source in "$@"; do
    sources="$sources
    \"$source\": \"$(sha "$BUILDINGS/$source")\","
  done
  simulated=''
  if [ -n "$MODEL" ]; then
    simulated="
  \"simulated\": \"$MODEL\","
  fi
  cat > "$out/$stem.provenance.json" <<JSON
{
  "class": "$class",
  "use": "$use",
  "pilot": "tools/openmodelica-event-reference/events/$pilot.mo",$simulated
  "pilot_sha256": "$(sha "$HERE/$pilot.mo")",
  "simulate_template_sha256": "$(sha "$HERE/$TEMPLATE")",
  "image": "$IMAGE",
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_sources": {${sources%,}
  },
  "settings": "cvode, one run per tolerance ($tolerances), $START to $stop s, output every $PERIOD s",
  "projection": "$PROJECTION",
  "command": "$COMMAND",
  "canonical_sha256": {${canonical%,}
  },
  "run_log_sha256": {${logs%,}
  },
  "raw": "$stem.tol-$tightest.raw.csv",
  "raw_sha256": {${raws%,}
  }
}
JSON
  echo "wrote $slug/$stem.provenance.json"
}

CDL='Buildings/Controls/OBC/CDL'
L="$CDL/Logical"
CONSUMERS="$L/Change.mo $CDL/Discrete/TriggeredSampler.mo $CDL/Discrete/TriggeredMax.mo \
  $CDL/Discrete/TriggeredMovingMean.mo $CDL/Reals/IntegratorWithReset.mo $CDL/Reals/PIDWithReset.mo \
  $L/Latch.mo $L/Toggle.mo $L/TimerAccumulating.mo $CDL/Integers/OnCounter.mo $L/Not.mo $L/Or.mo \
  $L/Pre.mo"
SAMPLES="$L/Sources/SampleTrigger.mo $CDL/Integers/OnCounter.mo $CDL/Discrete/TriggeredSampler.mo \
  $L/Not.mo $L/Latch.mo $CDL/Discrete/TriggeredMovingMean.mo $L/Pre.mo $CDL/Discrete/TriggeredMax.mo \
  $CDL/Reals/IntegratorWithReset.mo $CDL/Reals/PIDWithReset.mo $L/TimerAccumulating.mo $L/Toggle.mo \
  $L/And.mo"
INIT="$L/Change.mo $L/Edge.mo $L/Not.mo $L/Sources/SampleTrigger.mo $CDL/Integers/OnCounter.mo \
  $CDL/Discrete/TriggeredSampler.mo $L/Latch.mo $L/Toggle.mo $CDL/Discrete/TriggeredMax.mo \
  $CDL/Discrete/TriggeredMovingMean.mo $CDL/Reals/IntegratorWithReset.mo $CDL/Reals/PIDWithReset.mo \
  $L/TimerAccumulating.mo"
MIXTURES="$L/Change.mo $L/Not.mo $L/Sources/SampleTrigger.mo $L/Or.mo $L/And.mo $L/Xor.mo $L/Pre.mo \
  $CDL/Integers/OnCounter.mo $L/Latch.mo $L/Toggle.mo"
CLEAR="$L/Change.mo $L/Not.mo $L/Edge.mo $L/Sources/SampleTrigger.mo $L/Latch.mo $L/Toggle.mo \
  $CDL/Conversions/BooleanToReal.mo $CDL/Discrete/TriggeredSampler.mo $CDL/Discrete/TriggeredMax.mo \
  $CDL/Discrete/TriggeredMovingMean.mo $CDL/Reals/IntegratorWithReset.mo $CDL/Reals/PIDWithReset.mo"
MIXED="$L/Change.mo $L/Not.mo $L/Pre.mo $L/Latch.mo $L/Edge.mo $CDL/Integers/OnCounter.mo \
  $L/Sources/SampleTrigger.mo $L/Toggle.mo $L/Nor.mo"
RISE="$L/Sources/SampleTrigger.mo $L/Not.mo $L/Xor.mo $L/Latch.mo $L/Toggle.mo"
NEGATIVE="$L/Sources/SampleTrigger.mo $CDL/Integers/OnCounter.mo $CDL/Discrete/TriggeredSampler.mo \
  $L/Sources/Constant.mo"
if [ "$ONLY" = stage ]; then
  run_stage_pilot
  exit 0
fi
if [ "$ONLY" = stage-off-grid ]; then
  run_stage_frames_pilot StageOffGridPilot stage_off_grid 30 30 1
  run_stage_frames_pilot StageTenthFramePilot stage_tenth_frame 20 200 0.1
  exit 0
fi
if [ "$ONLY" = held-inputs ]; then
  SWEEP='compared with the engine at every frame'
  LINEAR='1e-6 1e-12'
  CURVED='1e-6 1e-8 1e-10 1e-12'
  R="$CDL/Reals"
  run_held_input_pilot DerivativePilot reals_derivative CDL.Reals.Derivative held_input \
    "$SWEEP" "$CURVED" "$R/Derivative.mo"
  run_held_input_pilot LimitSlewRatePilot reals_limit_slew_rate CDL.Reals.LimitSlewRate \
    held_input "$SWEEP" "$CURVED" "$R/LimitSlewRate.mo"
  run_held_input_pilot RampPilot reals_ramp CDL.Reals.Ramp held_input \
    "$SWEEP" "$CURVED" "$R/Ramp.mo"
  run_held_input_pilot MovingAveragePilot reals_moving_average CDL.Reals.MovingAverage \
    held_input "$SWEEP" "$LINEAR" "$R/MovingAverage.mo"
  run_held_input_pilot TimerAccumulatingPilot logical_timer_accumulating \
    CDL.Logical.TimerAccumulating held_input "$SWEEP" "$LINEAR" "$L/TimerAccumulating.mo"
  run_held_input_pilot IntegratorWithResetRampPilot reals_integrator_with_reset \
    CDL.Reals.IntegratorWithReset held_input "$SWEEP" "$LINEAR" "$R/IntegratorWithReset.mo"
  run_held_input_pilot SampledIntegrandPilot reals_integrator_with_reset \
    CDL.Reals.IntegratorWithReset sampled_integrand \
    'reference only: no test compares the engine with it until event iteration (issue #1166)' \
    1e-12 "$R/IntegratorWithReset.mo" "$L/Sources/SampleTrigger.mo" \
    "$CDL/Conversions/BooleanToReal.mo" "$CDL/Integers/OnCounter.mo"
  exit 0
fi
if [ "$ONLY" = pid-step ]; then
  # run_pid_pilot PILOT STEM START FRAMES PERIOD: one pilot of the two PID classes at every
  # tolerance. Past its last frame each runs one more period.
  run_pid_pilot() {
    TEMPLATE=simulate_pid_step.mos
    MODEL=${MODEL:-$1}
    START=$3
    FRAMES=$4
    PERIOD=$5
    PROJECTION="at each frame instant $3 + k * $5 s (k = 0 to $(($4 - 1))), the last row within 1e-6 s of it"
    run_held_input_pilot "$1" reals_pid 'CDL.Reals.PID and CDL.Reals.PIDWithReset' "$2" \
      'compared with the engine and with the reference of tools/pid-held-input-step at every frame' \
      '1e-6 1e-8 1e-10 1e-12' "$CDL/Reals/PID.mo" "$CDL/Reals/PIDWithReset.mo" \
      "$CDL/Reals/Limiter.mo" "$CDL/Reals/IntegratorWithReset.mo" "$CDL/Reals/Derivative.mo"
    MODEL=''
  }
  mkdir -p "$FIXTURES/reals_pid"
  python3 -B "$HERE/../../pid-held-input-step/pilots.py" "$FIXTURES/reals_pid"
  run_pid_pilot PIDReleasedPilot released 0 49 0.25
  run_pid_pilot PIDCrossingPilot crossing 8 49 0.25
  run_pid_pilot PIDFourSwitchesPilot four_switches 0 97 0.5
  for period in 0.25 5 20 60 900; do
    MODEL="PIDZeroErrorPilot(framePeriod=$period)"
    run_pid_pilot PIDZeroErrorPilot "zero_error.period-$period" 0 11 "$period"
  done
  exit 0
fi
if [ "$ONLY" = pulses ]; then
  # shellcheck disable=SC2086
  run_pulse_pilot PulseConsumersPilot 0.0 consumers $CONSUMERS
  # shellcheck disable=SC2086
  run_pulse_pilot SampleTriggerPilot 0.0 sample_triggers $SAMPLES
  # shellcheck disable=SC2086
  run_pulse_pilot SampleTriggerOffGridPilot 0.25 sample_trigger_off_grid $SAMPLES
  # The review round of GitHub #805: negated initialisation pulses and mixed cones at t = 0, on
  # and off the sample grid, and Latch/Toggle whose clr carries a pulse or a sample.
  # shellcheck disable=SC2086
  run_pulse_pilot InitNegatedPilot 0.0 init_negated $INIT
  # shellcheck disable=SC2086
  run_pulse_pilot InitNegatedOffGridPilot 0.25 init_negated_off_grid $INIT
  # shellcheck disable=SC2086
  run_pulse_pilot InitMixturesPilot 0.0 init_mixtures $MIXTURES
  # shellcheck disable=SC2086
  run_pulse_pilot InitMixturesOffGridPilot 0.25 init_mixtures_off_grid $MIXTURES
  # shellcheck disable=SC2086
  run_pulse_pilot LatchClearPilot 0.0 latch_clear $CLEAR
  # The second review of GitHub #805: a fallback cone on one input of a two-input consumer.
  # shellcheck disable=SC2086
  run_pulse_pilot MixedFallbackPilot 0.0 mixed_fallback $MIXED
  # Issue #810: clr's value before a frame, a negated sample beside a level.
  # shellcheck disable=SC2086
  run_pulse_pilot ClearRisePilot 1.5 clear_rise $RISE
  # Issue #835: runs that start before t = 0, on the grid of every trigger (-6 and -5.5 s) and
  # off the grid of all of them (-4.25 s).
  # shellcheck disable=SC2086
  run_pulse_pilot SampleTriggerNegativeStartPilot -6.0 sample_trigger_negative_start $NEGATIVE
  # shellcheck disable=SC2086
  run_pulse_pilot SampleTriggerNegativeStartShiftedPilot -5.5 sample_trigger_negative_start_shifted $NEGATIVE
  # shellcheck disable=SC2086
  run_pulse_pilot SampleTriggerNegativeStartOffGridPilot -4.25 sample_trigger_negative_start_off_grid $NEGATIVE
  exit 0
fi
TWO='initially_true rising_after_start'
# shellcheck disable=SC2086
run_pilot OnCounterPilot integers_on_counter on_counter CDL.Integers.OnCounter "$CDL/Integers/OnCounter.mo" '' $TWO
# The pulse pilot's result depends on Change too: its record binds that source as well.
ALSO="$CDL/Logical/Change.mo"
run_pilot OnCounterChangePilot integers_on_counter change_pulses CDL.Integers.OnCounter "$CDL/Integers/OnCounter.mo" change_pulses. change_pulses
ALSO=''
# shellcheck disable=SC2086
run_pilot TriggeredSamplerPilot discrete_triggered_sampler triggered_sampler CDL.Discrete.TriggeredSampler "$CDL/Discrete/TriggeredSampler.mo" '' $TWO
# shellcheck disable=SC2086
run_pilot TriggeredMaxPilot discrete_triggered_max triggered_max CDL.Discrete.TriggeredMax "$CDL/Discrete/TriggeredMax.mo" '' $TWO
# shellcheck disable=SC2086
run_pilot IntegratorWithResetPilot reals_integrator_with_reset integrator_with_reset CDL.Reals.IntegratorWithReset "$CDL/Reals/IntegratorWithReset.mo" '' $TWO
run_pilot IntegratorWithResetRampPilot reals_integrator_with_reset ramp CDL.Reals.IntegratorWithReset "$CDL/Reals/IntegratorWithReset.mo" ramp. ramp
# shellcheck disable=SC2086
run_pilot PIDWithResetPilot reals_pid_with_reset pid_with_reset CDL.Reals.PIDWithReset "$CDL/Reals/PIDWithReset.mo" '' $TWO
