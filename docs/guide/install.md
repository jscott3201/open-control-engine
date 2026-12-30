# Build from source

Use **Git**, **rustup** and a native linker for your platform. The first build
needs network access for the [pinned Rust toolchain]({{file: rust-toolchain.toml}})
and dependencies. Neither `oce-cli` nor `oce-api` is published to crates.io.

## Check the revision

If you have no checkout yet, clone the repository and enter it:
`git clone https://github.com/jscott3201/open-control-engine`, then
`cd open-control-engine`.

Use a POSIX shell at the root of a checkout containing the annotated release tag.
Save your edits first.

```bash names
git switch --detach refs/tags/{{tag}}
git rev-parse HEAD
```

The last line should print **{{commit}}**. Check the revision before continuing.

## Build and check the CLI

```sh
cargo build --locked -p oce-cli
target/debug/oce --version
```

Expect `oce {{version}}`. This installs nothing globally. Keep
the shell at the checkout root. If you set `CARGO_TARGET_DIR`, use the binary
under its `debug` directory instead. If Cargo can’t find `Cargo.toml`, check
that you entered `open-control-engine` after cloning.

**Next:** [test an economizer](sequence.md) with local files.
For a Rust host, you only need the checkout: [run the Quickstart](rust.md).
