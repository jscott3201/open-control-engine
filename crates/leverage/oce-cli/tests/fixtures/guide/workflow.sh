sequence=crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce
work=$(mktemp -d)
sed 's/^param dTHys : Real = 1$/param dTHys : Real = 3/' "$sequence" > "$work/wide.oce"
target/debug/oce validate "$work/wide.oce"
target/debug/oce check "$work/wide.oce"

target/debug/oce emit "$work/wide.oce" -o "$work/wide.jsonld"
target/debug/oce import "$work/wide.jsonld" -o "$work/back.oce"
target/debug/oce validate "$work/back.oce"
target/debug/oce check "$work/back.oce"

for model in "$sequence" "$work/back.oce"; do
  target/debug/oce replay "$model" - --retain-inputs <<'CSV'
time,TOut,TOutCut
0,300,295
60,294.5,295
120,293,295
180,294.5,295
240,296,295
CSV
done
