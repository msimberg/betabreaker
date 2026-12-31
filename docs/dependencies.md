# Dependency evidence

## Scope and evidence

This inventory covers the integrated domain-contract worker build, packages
installed for this build, code linked into `build/wasm/analysis_bg.wasm`, and
code emitted into `build/web/`. Development tools are not included in the
browser application unless an entry below explicitly identifies delivered
content.

The evidence commands used are:

```sh
npm ls --all
cargo metadata --format-version 1 --locked
cargo test --workspace --locked --target-dir build/cargo
cargo clippy --workspace --all-targets --locked --target-dir build/cargo -- -D warnings
cargo build --package analysis-wasm --release --target wasm32-unknown-unknown --locked --target-dir build/cargo
find build/wasm build/web -type f -print
strings build/wasm/analysis_bg.wasm
sha256sum build/cargo-home/registry/cache/index.crates.io-*/<crate>.crate
```

`package-lock.json` supplies npm registry URLs, integrity hashes, exact resolved
versions, and package licence fields. `Cargo.lock` supplies crates.io checksums
for ordinary Cargo packages. Downloaded archives in the project-local Cargo
registry have matching SHA-256 checksums and unpacked sources provide licence,
manifest, feature, and notice evidence. Optional npm packages for other
operating systems and CPU architectures remain locked but are not installed or
used by this build.

## Actual workspace Cargo resolution

Direct dependencies in `crates/analysis/Cargo.toml` are exactly
`serde = { version = "=1.0.230", features = ["derive"] }` and
`serde_json = "=1.0.154"`. The workspace `Cargo.lock` resolves the following
packages. No yanked serde 1.0.229 package is present. Checksums below match
both `Cargo.lock` and the downloaded `.crate` archives and sparse-index
records.

| Package | Checksum | Provenance | Licence | Rust version | Resolved features |
| --- | --- | --- | --- | --- | --- |
| `serde` 1.0.230 | `8437a8b4601ee770ce0c773480d21c760ee62f8fd64acfa662c4ab70a984f7a9` | <https://github.com/serde-rs/serde> | MIT OR Apache-2.0 | 1.71 | `default`, `derive`, `serde_derive`, `std` |
| `serde_core` 1.0.230 | `10d1b8f4d9b0d838d1d99669695e4f1624eee663c864b8082bf19e9ee97d9d28` | <https://github.com/serde-rs/serde> | MIT OR Apache-2.0 | 1.71 | `result`, `std` |
| `serde_derive` 1.0.230 | `b0ae7ca74a3d1f19b1f0505dd53c9be96d8f4b54175516764124da7422cfb85e` | <https://github.com/serde-rs/serde> | MIT OR Apache-2.0 | 1.71 | `default` |
| `serde_json` 1.0.154 | `e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6` | <https://github.com/serde-rs/json> | MIT OR Apache-2.0 | 1.71 | `default`, `std` |
| `itoa` 1.0.19 | `3bd1574e617a9a6c1f8f8181bd7e841e1f20e4277607ef28945765188d6284d4` | <https://github.com/dtolnay/itoa> | MIT OR Apache-2.0 | 1.68 | none |
| `memchr` 2.8.4 | `4566d79b1fa17cb1520b5ec00f8d8865b2121b8e2e27a6ebbac504f45d86eb36` | <https://github.com/BurntSushi/memchr> | Unlicense OR MIT | 1.61 | `alloc`, `std` |
| `zmij` 1.0.23 | `29666d0abbfad1e3dc4dcf6144730dd3a3ab225bbbdac83319345b1b44ccfc1b` | <https://github.com/dtolnay/zmij> | MIT | 1.71 | none |

The resolved packages contain packaged `LICENSE-MIT` files (and
`LICENSE-APACHE` for dual MIT or Apache-2.0 packages). No package `NOTICE` file
was found. `memchr` uses its MIT option for this distribution; the other dual
packages use the MIT option. `serde`'s `derive` feature selects
`serde_derive`, and no optional `preserve_order`, `arbitrary_precision`,
`float_roundtrip`, `unbounded_depth`, or serde `rc` feature is enabled.

## Delivered code and generated content

The production output contains the application HTML, its main and worker
modules, generated `analysis.js`, declarations, and `analysis_bg.wasm`. It has
no npm import or Vite helper module. The main and worker modules contain only
project code plus the bundled protocol guard code from the project. The
following entries cover the remaining delivered code.

| Component and exact version | Upstream provenance | Licence and evidence | Delivered role and notice |
| --- | --- | --- | --- |
| `analysis` and `analysis-wasm` 0.1.0 | Local `crates/analysis/` and `crates/analysis-wasm/` | Project source; no external package licence claimed | Native owner, domain, canonical protocol, vector generator tooling, and WASM adapter |
| `serde` 1.0.230, `serde_core` 1.0.230, `serde_json` 1.0.154 | crates.io archives and `Cargo.lock`; <https://github.com/serde-rs/serde> and <https://github.com/serde-rs/json> | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | JSON serialization/deserialization and canonical protocol codec in WASM. The MIT notice is included. |
| `itoa` 1.0.19 | <https://github.com/dtolnay/itoa> and `Cargo.lock` | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Integer formatting in the delivered `serde_json` codec. The MIT notice is included. |
| `zmij` 1.0.23 | <https://github.com/dtolnay/zmij> and `Cargo.lock` | MIT; packaged `LICENSE-MIT` | Floating-point formatting in the delivered `serde_json` codec. The MIT notice is included. |
| `memchr` 2.8.4 | <https://github.com/BurntSushi/memchr> and `Cargo.lock` | Unlicense OR MIT; packaged `UNLICENSE` and `LICENSE-MIT` | Resolved and compiled as a `serde_json` dependency. No distinct `memchr` symbol text was found in the emitted WASM; the MIT notice is retained for completeness. |
| `wasm-bindgen` 0.2.130, upstream commit `c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2` | <https://github.com/rustwasm/wasm-bindgen/tree/c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2> and `Cargo.lock` | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Adapter runtime in WASM and generated `analysis.js`. The MIT notice is included. |
| `cfg-if` 1.0.5 | <https://crates.io/crates/cfg-if/1.0.5> and `Cargo.lock` | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Compile-time configuration for `wasm-bindgen`. No distinct runtime symbol was found; the shared MIT notice is retained for completeness. |
| Rust `core`, `alloc`, `std`, and `panic_abort` 1.99.1, commit `58cf8f9c35b355199727627d07ae34a4e2846d67` | <https://github.com/rust-lang/rust/tree/58cf8f9c35b355199727627d07ae34a4e2846d67> and the pinned Nix rustc | MIT OR Apache-2.0; upstream `LICENSE-MIT` and `LICENSE-APACHE` | Statically linked Rust runtime. The Rust Project Contributors MIT notice is included. |
| `compiler_builtins` 0.1.160, commit `b6e15ef6c9c250f29a87d08ab1a62c1374558fe5` | <https://github.com/rust-lang/compiler-builtins/tree/b6e15ef6c9c250f29a87d08ab1a62c1374558fe5> and rustc sysroot | MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0); packaged `LICENSE.txt` | Compiler intrinsics statically linked by rustc. Its complete licence and attribution text is included. |
| `dlmalloc` 0.2.14, commit `f2c9f2b0c356e173b34c902f74641b8b3aeffb22` | <https://github.com/alexcrichton/dlmalloc-rs/tree/f2c9f2b0c356e173b34c902f74641b8b3aeffb22> and rustc sysroot | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Statically linked allocator. The Alex Crichton MIT notice is included. |

The delivered WASM has `alloc`, `core`, `std`, `wasm_bindgen`, and `dlmalloc`
symbols. It contains the source path `/rust/deps/dlmalloc-0.2.14/src/dlmalloc.rs`
and project protocol source paths. `strings build/wasm/analysis_bg.wasm`
observed `serde_json`, `serde_core`, `itoa`, and `zmij` symbol fragments along
with `analysis::protocol` functions. Its `__rust_start_panic` and `__rust_abort`
symbols agree with the release profile's `panic = "abort"` setting.

The target directory also contains `hashbrown`, `libc`, and Rust support
libraries listed in the upstream `library/Cargo.lock`. Their presence in the
full sysroot does not establish that all their code is in this small WASM
binary. No corresponding symbols were found in the emitted artifact, so they
are not listed as separately delivered code. No `NOTICE` file was found in the
delivered Rust or wasm-bindgen package sources. The dual MIT or Apache-2.0
packages use the MIT option for this distribution.

`THIRD_PARTY_NOTICES.md` contains the required delivered-path texts. Keep that
file with distributions of the generated application.

## Measured delivered sizes

The pre-change artifact was built from main
`5ba826bba831858e6b95191d8bbec74c22d280b4` after `npm run clean && npm run
build`. The current post-change artifact was produced from the clean
`npm run check` build pipeline (`npm run clean` followed by the `npm run build`
steps) using the same pinned toolchain (rustc 1.99.1, Cargo 1.99.0,
wasm-bindgen 0.2.130, Node 24.22.3, Vite 7.3.8, release profile with
`panic = "abort"` and `--locked --target wasm32-unknown-unknown`). The current
build files are newer than the measured runtime source files and match the
successful full-check build output.

| `build/web/` artifact file | Pre-change bytes | Current bytes |
| --- | --- | --- |
| `analysis_bg.wasm` | 27454 | 299120 |
| `analysis_bg.wasm.d.ts` | 762 | 693 |
| `analysis.d.ts` | 1907 | 1814 |
| `analysis.js` | 8714 | 8528 |
| `index.html` | 650 | 650 |
| `assets/main-pR64zFwp.js` / `assets/main-BK_0e3gJ.js` | 6319 | 31674 |
| `assets/worker-Cjx_w2dN.js` / `assets/worker-CnFt7lf-.js` | 1096 | 3561 |
| Complete `build/web/` file set | 46902 | 346040 |

The generated files copied from `build/wasm/` are `analysis_bg.wasm` (299120
bytes), `analysis_bg.wasm.d.ts` (693 bytes), `analysis.d.ts` (1814 bytes) and
`analysis.js` (8528 bytes). The current complete `build/web/` set therefore
contains only those four files, `index.html` and the two hashed JavaScript
assets listed above.

The current `analysis_bg.wasm` SHA-256 is
`6c44efc9c9c5b29f5387913408deadaedac99ca6c12814dc79977a26c6643ebc`, which
matches the previously verified post-change WASM artifact. The generated
bindings and worker asset are also unchanged in size from that measurement.
The earlier documented complete `build/web/` total of 344153 bytes was taken
before the TypeScript correlation fallback and Unicode validation changes. The
current total is 1887 bytes larger than that earlier post-change measurement,
and the whole difference is in the hashed main client bundle
(`assets/main-BK_0e3gJ.js`), not in the Rust/WASM artifact.

The increase reflects the domain model, canonical JSON protocol, validation,
generated schema strings, serialization codec and current client validation in
the WASM and bundled client. These are raw file-size measurements for
equivalent clean builds, not memory, latency, throughput, or workload-fit
claims.

## Ordinary Cargo build dependencies

These packages execute while compiling procedural macros. They are present in
`Cargo.lock` but are not linked into the browser WASM as their own runtime
crates. `wasm-bindgen-shared` also supplies data used by the macro and build
process.

| Packages and versions | Provenance and licence evidence | Role |
| --- | --- | --- |
| `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared` 0.2.130 | crates.io packages in `Cargo.lock`; MIT OR Apache-2.0 | Build-time binding generation |
| `serde_derive` 1.0.230 | crates.io package in `Cargo.lock`; check `b0ae7ca74a3d1f19b1f0505dd53c9be96d8f4b54175516764124da7422cfb85e`; MIT OR Apache-2.0 | Build-time derive macro generation for the native protocol types |
| `bumpalo` 3.20.4, `proc-macro2` 1.0.113, `quote` 1.0.47, `rustversion` 1.0.23, `syn` 3.0.12 | crates.io packages in `Cargo.lock`; each declares MIT OR Apache-2.0 | Procedural macro support |
| `unicode-ident` 1.0.27 | crates.io package in `Cargo.lock`; MIT OR Apache-2.0 OR Unicode-3.0 | Identifier support for procedural macros |

Their licences permit the development use. They need no browser-distribution
notice when their code is not delivered.

## npm development packages

All direct packages are exact development dependencies. No direct or transitive
npm package is imported by browser source or copied into production output.

| Packages installed for this build | Upstream provenance | Licence evidence | Role |
| --- | --- | --- | --- |
| `@playwright/test`, `playwright`, `playwright-core` 1.66.1 | npm packages linked from `package-lock.json`; <https://github.com/microsoft/playwright> | Package metadata and `LICENSE`: Apache-2.0 | Browser test runner and browser control |
| `typescript`, `@typescript/typescript-linux-x64` 7.1.2 | npm packages; <https://github.com/microsoft/TypeScript>, package commit `715a8bf8d11b6ffac48be74167ea8caefa09e7a7` | Package metadata, `LICENSE`, and `NOTICE.txt`: Apache-2.0 with third-party notices | Strict no-emit TypeScript checking |
| `vite` 7.3.8 | npm package; <https://github.com/vitejs/vite> | Package metadata and `LICENSE.md`: MIT | Development, production build, and preview servers |
| `esbuild`, `@esbuild/linux-x64` 0.28.1 | npm packages; <https://github.com/evanw/esbuild> | Package metadata and `LICENSE.md`: MIT | Vite transformation. The override selects the patched release in Vite's supported range. |
| `rollup`, `@rollup/rollup-linux-x64-gnu` 4.71.1 | npm packages; <https://github.com/rollup/rollup> | Package metadata and `LICENSE.md`: MIT for core; the notice also lists bundled 0BSD, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-3-Clause, BSL-1.0, ISC, MIT, Unicode-3.0, Unlicense, and Zlib code | Vite bundling and native binding |
| `@types/estree` 1.0.11 | npm package; <https://github.com/DefinitelyTyped/DefinitelyTyped> | Package metadata: MIT | Build-time ESTree declarations |
| `fdir` 6.5.0, `picomatch` 4.0.7, `tinyglobby` 0.2.17 | npm packages linked from `package-lock.json` | Package `LICENSE` files: MIT | File discovery |
| `postcss` 8.5.35, `nanoid` 3.3.20, `source-map-js` 1.3.0 | npm packages linked from `package-lock.json` | Package `LICENSE` files: MIT for PostCSS and nanoid; BSD-3-Clause for source-map-js | CSS and source-map support available to Vite |
| `picocolors` 1.1.1 | npm package linked from `package-lock.json` | Package `LICENSE`: ISC | Terminal colour support |

The lock also records the unselected platform binaries at the same versions as
their parent packages. It records optional Vite integrations that are not
installed, including Sass, Less, Stylus, Lightning CSS, and YAML support. This
shell does not use those integrations.

## Nix development tools

`shell.nix` pins nixpkgs revision
`c0e0185d28c3e3e945c9a937dc59cc1f7ea5c684` through the exact release tarball
and verified tree hash. Package provenance is
<https://github.com/NixOS/nixpkgs/tree/c0e0185d28c3e3e945c9a937dc59cc1f7ea5c684>.

| Tool and exact version | Upstream provenance and licence | Role |
| --- | --- | --- |
| rustc 1.99.1, commit `58cf8f9c35b355199727627d07ae34a4e2846d67` | Rust source at that commit; MIT OR Apache-2.0 | Compile and target WASM. Rustc is not itself delivered. |
| Cargo 1.99.0, commit `5f94df4789f005f9a352888e8355ffc645b7ed0e` | Cargo source at that commit; MIT OR Apache-2.0 | Resolve locked packages and execute builds and tests |
| rustfmt 1.10.0 and Clippy 0.1.99 from Rust 1.99.1 | Rust source at commit `58cf8f9c35b355199727627d07ae34a4e2846d67`; MIT OR Apache-2.0 | Format and lint |
| LLVM and LLD 23.1.6 | <https://github.com/llvm/llvm-project>; Apache-2.0 WITH LLVM-exception | Rust code generation and WASM linking. The compiler and linker are not themselves delivered. |
| `wasm-bindgen-cli` 0.2.130 | <https://github.com/rustwasm/wasm-bindgen>; MIT OR Apache-2.0 | Generate web bindings. The CLI is not delivered. |
| Node.js 24.22.3 and npm 11.19.1 | <https://github.com/nodejs/node>, MIT; <https://github.com/npm/cli>, Artistic-2.0 | Execute JavaScript tools and unit tests |
| Chromium 159.0.8154.112 | <https://github.com/chromium/chromium>; BSD-3-Clause with its upstream third-party licences | Headless browser test runtime. It is not delivered with the application. |
| Nix with nixpkgs 26.11 revision `c0e0185d28c3e3e945c9a937dc59cc1f7ea5c684` | <https://github.com/NixOS/nix>; LGPL-2.1-or-later | Reproducible tool acquisition. Nix is not delivered. |

The delivered-path licences above permit this local browser distribution with
the supplied notices. Development-only licences do not create a browser notice
requirement because their packages are not copied or executed there.
