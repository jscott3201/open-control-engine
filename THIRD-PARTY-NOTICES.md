# Third-party notices

The Open Control Engine is dual-licensed under the Apache License, Version 2.0
([LICENSE-APACHE](LICENSE-APACHE)) or the MIT license ([LICENSE-MIT](LICENSE-MIT)), at your option.
The material below is under another licence, instead of or as well as those. Each entry says what
it is, where it sits, which licence covers it and where that licence's text is kept; every licence
file it names stays beside the material it covers.

## Modelica Buildings Library sources and modelica-json translations

`third_party/` vendors upstream Modelica Buildings CDL sources, modelica-json CXF translations and
its CXF-Core document verbatim, under their own license — see
[`third_party/modelica-buildings-cdl/README.md`](third_party/modelica-buildings-cdl/README.md). That
tree sits outside every crate root, so `cargo package` never ships it.

The Modelica Buildings Library's licence is a revised 3-clause BSD licence with one added paragraph
covering contributed enhancements, Copyright (c) 1998-2026 Modelica Association, IBPSA, The Regents
of the University of California through Lawrence Berkeley National Laboratory, and contributors.
Its full text is vendored verbatim at
[`third_party/modelica-buildings-cdl/Buildings/legal.html`](third_party/modelica-buildings-cdl/Buildings/legal.html),
the path it occupies upstream; the modelica-json translations and the CXF-Core document beside the
sources are derived copies under the same licence.

## The LBNL funnel port in `oce-verify`

`crates/leverage/oce-verify/src/funnel/` is a Rust port of LBNL
[funnel](https://github.com/lbl-srg/funnel)'s C sources (commit `a12fa96`), a derived work under
funnel's own licence: a 3-clause BSD licence with one added clause on enhancements, Copyright (c)
2020 The Regents of the University of California through Lawrence Berkeley National Laboratory.
Its licence and copyright notice are reproduced verbatim in
[`LICENSE-funnel`](crates/leverage/oce-verify/LICENSE-funnel) at that crate's root, so the notice
ships with the port wherever the crate does. `oce-verify`'s `license` field says so,
`(MIT OR Apache-2.0) AND BSD-3-Clause-LBNL`: it is the one crate here that is not under the dual
licence alone, and `deny.toml` allows that identifier for it and for no other crate. funnel's own
test inputs, vendored as test data under
`crates/leverage/oce-verify/tests/fixtures/funnel/upstream/`, carry the same two files beside them.

## Unicode Character Database excerpts in `oce-cxf`

`crates/oce-cxf/tests/fixtures/unicode/` holds three verbatim Unicode 17.0.0 excerpts from
`DerivedGeneralCategory.txt` and `DerivedCoreProperties.txt`. They supply the category and
default-ignorable data for the `oce-diag` tables and the exhaustive `oce-cxf` tests, under
the Unicode License v3. Its full text is the [`LICENSE`](crates/oce-cxf/tests/fixtures/unicode/LICENSE)
beside them, so the notice ships with the excerpts wherever the crate does.

## IBM Plex in the documentation website

`website/src/theme/fonts/` holds 18 font files of IBM Plex, unaltered, under the SIL Open Font
License 1.1, Copyright © 2017 IBM Corp. with Reserved Font Name "Plex". All 12 files of Plex Sans
come from IBM's npm package `@ibm/plex-sans` 2.0.0, and all six of Plex Mono from
`@ibm/plex-mono` 2.5.0, each from its folder `fonts/split/woff2/`. Both packages carry the same
licence text. It is the [`LICENSE.txt`](website/src/theme/fonts/LICENSE.txt) beside the fonts, and
the website serves it beside them too. [`SHA256SUMS`](website/src/theme/fonts/SHA256SUMS) pins every
file, and `website/src/theme/theme.css` takes the `unicode-range` of each part from the stylesheets
beside the files in that folder. The fonts ship with the website only, never with a crate.
