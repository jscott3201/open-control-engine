#!/bin/sh
# Run the event-iteration pilots of docs/design/event-iteration.md section 13 (issue #1193, step
# E1 of the note's build plan) in an OpenModelica container, each under cvode, dassl and euler,
# and project their results onto their frames with canonicalize.py, into OUTPUT. No table from
# these runs is committed yet: step E2 (issue #1194) takes them in the image the pin advance of
# issue #1187 chooses. No test runs this script or reads what it writes.
#
#   docker pull "$IMAGE"                       # once, by digest, with network
#   sh run_pilots.sh [--image IMAGE] BUILDINGS_CHECKOUT MSL_CHECKOUT OUTPUT [PILOT...]
#
# BUILDINGS_CHECKOUT and MSL_CHECKOUT are lbl-srg/modelica-buildings and
# OpenModelica/OpenModelica-ModelicaStandardLibrary at the commits ../events/regenerate.sh pins,
# checked by their git tree hash, and clean; that script's header says how to fetch them. The
# image is the one it pins too. The image and both library pins are read from that script, so the
# pin advance of issue #1187 moves these runs with the committed event evidence. --image names
# another image for a run outside the pin (as the note's 1.27.1 runs were at the time): it must be given by
# digest, <repository>@sha256:<64 hex digits>, and be present already, since no run pulls, and
# every record of the run says the image is not the pin. OUTPUT is created if absent, once every
# check on the arguments, the libraries and the image has passed; a failed check says which and
# writes nothing. With PILOT names only those pilots run; by default all of them, in the order
# `python3 -I canonicalize.py pilots` prints.
#
# Each run has its own container: no network, the host user, 4 CPUs and 4 GB, both libraries and
# this directory read-only, simulate.mos with @PILOT@ and @METHOD@ replaced. For each pilot, with
# <stem> its file stem (`canonicalize.py stem`), the script first removes the files below that an
# earlier run wrote, then writes into OUTPUT, per solver:
#   <stem>.<solver>.run.log        omc's output, without its compile and simulation times
#   <stem>.<solver>.raw.csv        the result as OpenModelica wrote it, if the simulation finished
#   <stem>.<solver>.canonical.csv  the frames 0 to 9 s (canonicalize.py)
# and <stem>.solvers.csv (whether the three solvers agree, column by column) and
# <stem>.provenance.json (the image, omc's version, the libraries, the digest of every source and
# of every file written). canonicalize.py writes no table for a pilot unless all three of its
# results project. PreNotLoopPilot is expected to stop at initialization at OpenModelica's limit of
# 20 event iterations; canonicalize.py checks that its logs say so, and it has no result or table.
# Docker images and libraries are left as they are.
set -eu

HERE=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
PINS="$HERE/../events/regenerate.sh"
SOLVERS='cvode dassl euler'
SETTINGS='each of cvode, dassl and euler, tolerance 1e-6, 0 to 9.3 s, output every 0.1 s and before and after every event, every variable, -emit_protected'
PROJECTION='at each frame instant 0 to 9 s, the last row within 1e-6 s of it; the last row of the run, at 9.3 s, is never read'
COMMAND='docker run --rm --pull=never --network none --memory 4g --cpus 4 --user <host-uid>:<host-gid> -e HOME=/work -v <buildings>:/libs/buildings:ro -v <msl>:/libs/msl:ro -v tools/openmodelica-event-reference/iteration:/scripts:ro -v <run directory>:/work -w /work <image> omc /work/run.mos'

usage() {
  echo 'usage: sh run_pilots.sh [--image REPOSITORY@sha256:DIGEST] BUILDINGS_CHECKOUT MSL_CHECKOUT OUTPUT [PILOT...]' >&2
  exit 2
}

# pin NAME: the single value of NAME='...' in ../events/regenerate.sh, which must be the whole
# line and not empty.
pin() {
  if [ "$(grep -c "^$1='" "$PINS")" -ne 1 ]; then
    echo "run_pilots.sh: $PINS does not set $1 exactly once" >&2
    exit 1
  fi
  value=$(sed -n "s/^$1='\\([^']*\\)'\$/\\1/p" "$PINS")
  if [ -z "$value" ]; then
    echo "run_pilots.sh: $PINS sets $1, but not as $1='VALUE' alone on its line" >&2
    exit 1
  fi
  printf '%s\n' "$value"
}

PINNED_IMAGE=$(pin IMAGE)
BUILDINGS_COMMIT=$(pin BUILDINGS_COMMIT)
BUILDINGS_TREE=$(pin BUILDINGS_TREE)
MODELICA_COMMIT=$(pin MODELICA_COMMIT)
MODELICA_TREE=$(pin MODELICA_TREE)

IMAGE=$PINNED_IMAGE
if [ "${1:-}" = --image ]; then
  [ "$#" -ge 2 ] || usage
  IMAGE=$2
  shift 2
fi
[ "$#" -ge 3 ] || usage
case "$IMAGE" in
  *@sha256:*) ;;
  *) echo "run_pilots.sh: the image must be named by digest: $IMAGE" >&2; exit 2 ;;
esac
REPOSITORY=${IMAGE%@sha256:*}
case "$REPOSITORY" in
  '' | *[!A-Za-z0-9._/:-]*) echo "run_pilots.sh: not an image repository: $REPOSITORY" >&2; exit 2 ;;
esac
DIGEST=${IMAGE##*@sha256:}
case "$DIGEST" in
  *[!0-9a-f]*) echo "run_pilots.sh: not a sha256 digest: $DIGEST" >&2; exit 2 ;;
esac
if [ "${#DIGEST}" -ne 64 ]; then
  echo "run_pilots.sh: not a sha256 digest: $DIGEST" >&2
  exit 2
fi
if [ "$IMAGE" = "$PINNED_IMAGE" ]; then
  IS_PIN=true
else
  IS_PIN=false
fi

BUILDINGS=$(CDPATH='' cd -- "$1" && pwd)
MODELICA=$(CDPATH='' cd -- "$2" && pwd)
OUTPUT=$3
shift 3

ALL=$(python3 -I "$HERE/canonicalize.py" pilots)
if [ "$#" -eq 0 ]; then
  # shellcheck disable=SC2086
  set -- $ALL
fi
for pilot in "$@"; do
  case "
$ALL
" in
    *"
$pilot
"*) ;;
    *) echo "run_pilots.sh: unknown pilot $pilot; canonicalize.py pilots lists them" >&2; exit 2 ;;
  esac
done

# expect WHAT ACTUAL PINNED: stop with a message unless ACTUAL is PINNED.
expect() {
  if [ "$2" != "$3" ]; then
    echo "run_pilots.sh: $1 is '$2', not '$3' as ../events/regenerate.sh pins it" >&2
    exit 1
  fi
}

# clean NAME CHECKOUT: stop with a message unless CHECKOUT has no local change.
clean() {
  changes=$(git -C "$2" status --porcelain) || {
    echo "run_pilots.sh: cannot read the status of the $1 checkout $2" >&2
    exit 1
  }
  if [ -n "$changes" ]; then
    echo "run_pilots.sh: the $1 checkout $2 has local changes:" >&2
    printf '%s\n' "$changes" >&2
    exit 1
  fi
}

expect "the Buildings checkout's commit" "$(git -C "$BUILDINGS" rev-parse HEAD)" "$BUILDINGS_COMMIT"
expect "the Buildings checkout's tree" "$(git -C "$BUILDINGS" rev-parse 'HEAD^{tree}')" "$BUILDINGS_TREE"
expect "the MSL checkout's commit" "$(git -C "$MODELICA" rev-parse HEAD)" "$MODELICA_COMMIT"
expect "the MSL checkout's tree" "$(git -C "$MODELICA" rev-parse 'HEAD^{tree}')" "$MODELICA_TREE"
clean Buildings "$BUILDINGS"
clean MSL "$MODELICA"
if ! docker image inspect "$IMAGE" --format '{{json .RepoDigests}}' | grep -Fq "sha256:$DIGEST"; then
  echo "run_pilots.sh: no image $IMAGE here; pull it by digest first, since no run pulls" >&2
  exit 1
fi
OMC_VERSION=$(docker run --rm --pull=never --network none "$IMAGE" omc --version)
ARCHITECTURE=$(docker image inspect "$IMAGE" --format '{{.Architecture}}')

# Every check has passed: only now is the output directory created.
mkdir -p -- "$OUTPUT"
OUTPUT=$(CDPATH='' cd -- "$OUTPUT" && pwd)

sha() { shasum -a 256 "$1" | cut -d' ' -f1; }

work=''
trap 'if [ -n "$work" ]; then rm -rf "$work"; fi' EXIT

# run_one PILOT STEM SOLVER: simulate PILOT under SOLVER and write its log and, if the simulation
# finished, its result into OUTPUT. Whether the run ended as the pilot should is canonicalize.py's
# to judge.
run_one() {
  work=$(mktemp -d)
  sed -e "s/@PILOT@/$1/g" -e "s/@METHOD@/$3/g" "$HERE/simulate.mos" > "$work/run.mos"
  status=0
  docker run --rm --pull=never --network none --memory 4g --cpus 4 \
    --user "$(id -u):$(id -g)" -e HOME=/work \
    -v "$BUILDINGS":/libs/buildings:ro -v "$MODELICA":/libs/msl:ro -v "$HERE":/scripts:ro \
    -v "$work":/work -w /work "$IMAGE" omc /work/run.mos > "$work/omc.log" 2>&1 || status=$?
  # omc reports its compile and simulation times; they vary run to run, so the log drops them.
  grep -v '^    time[A-Za-z]* = ' "$work/omc.log" > "$OUTPUT/$2.$3.run.log" || true
  if [ "$status" -ne 0 ]; then
    cat "$OUTPUT/$2.$3.run.log" >&2
    echo "run_pilots.sh: $1 under $3: the container exited with status $status" >&2
    exit 1
  fi
  if grep -q 'The simulation finished successfully' "$OUTPUT/$2.$3.run.log"; then
    cp "$work/${1}_res.csv" "$OUTPUT/$2.$3.raw.csv"
  fi
  rm -rf "$work"
  work=''
}

# record PILOT STEM: write STEM.provenance.json, binding the run to its inputs and outputs.
record() {
  sources=''
  for source in $(python3 -I "$HERE/canonicalize.py" sources "$1"); do
    sources="$sources
    \"$source\": \"$(sha "$BUILDINGS/$source")\","
  done
  files=''
  for solver in $SOLVERS; do
    for file in "$2.$solver.run.log" "$2.$solver.raw.csv" "$2.$solver.canonical.csv"; do
      if [ -f "$OUTPUT/$file" ]; then
        files="$files
    \"$file\": \"$(sha "$OUTPUT/$file")\","
      fi
    done
  done
  if [ -f "$OUTPUT/$2.solvers.csv" ]; then
    files="$files
    \"$2.solvers.csv\": \"$(sha "$OUTPUT/$2.solvers.csv")\","
  fi
  cat > "$OUTPUT/$2.provenance.json" <<JSON
{
  "pilot": "tools/openmodelica-event-reference/iteration/$1.mo",
  "pilot_sha256": "$(sha "$HERE/$1.mo")",
  "simulate_template_sha256": "$(sha "$HERE/simulate.mos")",
  "canonicalize_sha256": "$(sha "$HERE/canonicalize.py")",
  "image": "$IMAGE",
  "image_is_pin": $IS_PIN,
  "omc": "$OMC_VERSION",
  "architecture": "$ARCHITECTURE",
  "buildings_commit": "$BUILDINGS_COMMIT",
  "buildings_tree": "$BUILDINGS_TREE",
  "msl_commit": "$MODELICA_COMMIT",
  "msl_tree": "$MODELICA_TREE",
  "class_sources": {${sources%,}
  },
  "settings": "$SETTINGS",
  "projection": "$PROJECTION",
  "command": "$COMMAND",
  "files": {${files%,}
  }
}
JSON
}

for pilot in "$@"; do
  stem=$(python3 -I "$HERE/canonicalize.py" stem "$pilot")
  for solver in $SOLVERS; do
    rm -f "$OUTPUT/$stem.$solver.run.log" "$OUTPUT/$stem.$solver.raw.csv" \
      "$OUTPUT/$stem.$solver.canonical.csv"
  done
  rm -f "$OUTPUT/$stem.solvers.csv" "$OUTPUT/$stem.provenance.json"
  for solver in $SOLVERS; do
    run_one "$pilot" "$stem" "$solver"
  done
  python3 -I "$HERE/canonicalize.py" project "$pilot" "$OUTPUT"
  record "$pilot" "$stem"
  echo "wrote $stem.provenance.json ($pilot, $OMC_VERSION)"
done
