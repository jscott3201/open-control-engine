set -eu
cargo build --locked -p oce-api --example capture
for mode in B R N RN Q RQ NQ RNQ; do
  echo "$mode"
  OCE_MATRIX=$mode target/debug/examples/capture _proof/829/"$mode"
done
