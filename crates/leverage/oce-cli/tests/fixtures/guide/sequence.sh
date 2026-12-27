target/debug/oce check crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce

target/debug/oce verify \
  crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json \
  --subject crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce

target/debug/oce check econ_enable.oce
