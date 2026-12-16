#!/usr/bin/env bash
# Run from the connector checkout. All builds and source edits happen in a new archive.
set -euo pipefail
library=$(cd "${1:?library checkout}" && pwd)
checkout=$PWD
out=${2:?new output directory}
release=ae0c91e42f491fc08f2c685111229ed7243a09a3
mkdir "$out"
git archive "$release" | tar -x -C "$out"
p=_proof/829
mkdir -p "$out/$p/library"
cp scripts/connector-evidence/*.{py,rs,sh,patch} "$out/$p/"
cp scripts/connector-evidence/expected.tsv "$out/$p/"
git ls-tree -r --name-only "$release" | grep -E '\.(jsonld|cxf.json)$' > "$out/$p/paths"
git -C "$library" archive ebeca1a8c693a6ed525a7ae1832e41829f19a72c '*.jsonld' |
  tar -x -C "$out/$p/library"
cp Cargo.{toml,lock} "$out/$p/"
git diff "$release" -- crates/oce-api/src/frame_inputs.rs crates/oce-cxf/Cargo.toml \
  crates/oce-cxf/src crates/oce-model/src/lib.rs crates/oce-validate/src > "$out/$p/source.patch"
cd "$out"
export GIT_CEILING_DIRECTORIES="$(dirname "$PWD")"
test ! -e .git
find "$p/library" -type f | LC_ALL=C sort >> "$p/paths"
cp "$p/capture.rs" crates/oce-api/examples/
capture() { cargo run --locked -p oce-api --example capture -- "$p/$1"; }
capture release
python3 "$p/minted.py"
python3 "$p/controls.py"
cp crates/oce-validate/src/rules/{unify,release_unify}.rs
cp crates/oce-validate/src/rules/{crossed_bounds,release_bounds}.rs
git apply "$p/nested.patch"
cp crates/oce-cxf/src/resolve/{nested_boundaries,release_agreement}.rs
git apply -R "$p/nested.patch"
git apply "$p/source.patch"
# Keep the new dependency graph, but isolate connector semantics from version bytes.
sed 's/0\.12\.0/0.11.0/g' "$p/Cargo.lock" > Cargo.lock
python3 "$p/switch.py"
bash "$p/run.sh"
python3 "$p/equivalence.py" release B
python3 "$p/compare.py" > "$p/summary"
python3 "$p/oracle.py" > "$p/source-gaps"
test ! -s "$p/source-gaps"
python3 "$p/index.py" "$p" > "$p/changes.tsv"
diff -u "$p/expected.tsv" "$p/changes.tsv"
python3 "$p/mutation.py" "$p"
cp -R "$p/pristine/." crates/
rm crates/oce-validate/src/rules/{release_unify,release_bounds}.rs \
   crates/oce-cxf/src/resolve/release_agreement.rs
if grep -r --include='*.rs' OCE_MATRIX crates; then exit 1; fi
capture final
python3 "$p/equivalence.py" RNQ final
cp "$p"/Cargo.{toml,lock} .
capture post
python3 "$p/check_post.py" "$p/final" "$p/post"
cp "$p/sidecars.rs" crates/oce-api/examples/
cargo run --locked -p oce-api --example sidecars > "$p/signals.txt"
python3 - "$p/signals.txt" <<'PY'
import hashlib
import sys
from pathlib import Path

data = Path(sys.argv[1]).read_bytes()
digest = hashlib.sha256(data).hexdigest()
print("Imported signal records:", data.count(b"\n"), digest)
assert data.count(b"\n") == 827
assert digest == "9a23b0395e81a66b33297e097d0373bc0bccd7b56912ad02111b1b5380fd231f"
PY
archive=$PWD
cd "$checkout"
python3 "$archive/$p/goldens.py" "$archive/$p" > "$archive/$p/goldens.txt"
