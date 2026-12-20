---
section: Changed
---
- `oce-cadence`'s golden table of instants is now checked bit for bit on x86_64 and aarch64 in
  debug and release codegen, and on macOS arm64, and the crate is built without `std` for
  `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` and `wasm32-unknown-unknown` (#1270).
