# Dependencies

## Purpose and scope

This document explains why third-party components are present, which code
reaches the browser and which licence and notice obligations follow from
distributing it. It covers the generated application in `build/web/`, build-only
Rust macro packages, JavaScript build and test tools, and the Nix development
toolchain.

## Delivered components

The production output contains `index.html`, the main and worker JavaScript
bundles, generated `analysis.js` bindings and `analysis_bg.wasm`. Browser
source imports only project TypeScript modules. Vite bundles project code and
copies generated WASM bindings into `build/web/`.

| Component | Delivered role and why it is used |
| --- | --- |
| `analysis` and `analysis-wasm` (project crates) | Compile into `analysis_bg.wasm`. The `analysis` crate owns session state, domain records, validation and the canonical JSON protocol. The `analysis-wasm` crate is a thin string-adapter export for the browser worker. |
| `serde` and `serde_core` | Supply the serialization and deserialization traits used by protocol types. Runtime serialization code links into WASM. |
| `serde_json` | Parses request JSON and serializes canonical response JSON inside WASM. |
| `itoa` and `zmij` | Format integers and floating-point numbers for `serde_json`. Their formatting code is linked into WASM. |
| `memchr` | Supplies byte-search helpers to `serde_json` parsing. Its MIT notice is retained for completeness. |
| `wasm-bindgen` | Links the Rust export boundary to JavaScript and supplies the generated `analysis.js` glue used by the worker. |
| `cfg-if` | Compile-time conditional-compilation macros used by `wasm-bindgen`. It adds no separate runtime component of its own. |
| Rust `core`, `alloc`, `std` and `panic_abort` | Rust core and standard-library code linked statically into WASM. The workspace release profile sets `panic = "abort"`. |
| `compiler_builtins` (with `libm` and compiler-rt sources) | Compiler intrinsics and math primitives that `rustc` links statically into the WASM binary. |
| `dlmalloc` | The heap allocator linked statically into the WASM binary. |

The `protocol_vectors` binary in `crates/analysis/src/bin/protocol_vectors.rs`
is a native build and test tool that writes canonical JSON golden files. It is
not linked into WASM and produces no files in `build/web/`.

The `fixture_vectors` binary is likewise a native build and test tool that
muxes synthetic MP4 test fixtures into `build/fixtures/` and is not linked
into WASM.

### Provenance of sysroot and binding code

Crates such as `serde` and `serde_json` come from crates.io archives. The Rust
standard-library pieces, `compiler_builtins` and `dlmalloc` come instead from
the Rust sysroot shipped inside the pinned Nix `rustc` package, so they do not
appear as ordinary resolved packages in the Cargo dependency graph. Their
matching upstream source trees are:

- Rust standard library: <https://github.com/rust-lang/rust/tree/58cf8f9c35b355199727627d07ae34a4e2846d67>
- `compiler_builtins`: <https://github.com/rust-lang/compiler-builtins/tree/b6e15ef6c9c250f29a87d08ab1a62c1374558fe5>
- `dlmalloc` (`dlmalloc-rs`): <https://github.com/alexcrichton/dlmalloc-rs/tree/f2c9f2b0c356e173b34c902f74641b8b3aeffb22>
- `wasm-bindgen` bindings and runtime: <https://github.com/rustwasm/wasm-bindgen>

## Measured delivered sizes

These byte counts come from a clean release build (`npm run clean` followed
by `npm run build`) with the pinned Nix toolchain, Cargo release profile
(`panic = "abort"`) and `--locked --target wasm32-unknown-unknown`.

| `build/web/` artifact file | Bytes |
| --- | ---: |
| `analysis_bg.wasm` | 298916 |
| `analysis_bg.wasm.d.ts` | 693 |
| `analysis.d.ts` | 2333 |
| `analysis.js` | 9031 |
| `index.html` | 650 |
| `.vite/manifest.json` | 540 |
| `assets/main-C1keVrCU.js` | 52 |
| `assets/main-DLgrvtMj.js` | 31122 |
| `assets/worker-C6nlEgZL.js` | 3521 |
| Complete `build/web/` file set | 346858 |

`build/wasm/` supplies `analysis_bg.wasm`, `analysis_bg.wasm.d.ts`,
`analysis.d.ts` and `analysis.js`, which are copied unchanged into
`build/web/`. The complete `build/web/` output consists of those four files,
`index.html`, `.vite/manifest.json`, and the three hashed JavaScript assets
listed above. The WASM
binary contains the domain model, canonical JSON protocol and serialization
codec together with Rust standard library and `wasm-bindgen` runtime code.
The `analysis_bg.wasm` SHA-256 is
`62e40f5b60728f261f33e39d590fd440977de70ae77529dc63540e606356ab4c`.

The values above are raw uncompressed file sizes.

## Build-only Rust macro packages

Procedural macro crates run on the host during compilation. Cargo dependency
trees list them under package dependencies, but a `proc-macro` crate is not
linked into WASM as a runtime library:

- `serde_derive` expands the `Serialize` and `Deserialize` implementations for
  protocol types. Only the generated trait implementations enter the binary,
  not the macro crate itself.
- `wasm-bindgen-macro` and `wasm-bindgen-macro-support` generate the Rust
  export shims and the JavaScript binding glue.
- `syn`, `quote`, `proc-macro2`, `unicode-ident`, `bumpalo` and `rustversion`
  support parsing, token generation and macro compilation for those
  procedural macros.

`wasm-bindgen-shared` is an ordinary library crate, not a procedural macro.
It defines the type and export metadata shared by the `wasm-bindgen` runtime
crate and its macro crates during binding generation.

These packages declare permissive licences (MIT or Apache-2.0, with a
Unicode-3.0 option on `unicode-ident`). Their licences permit build-time use.
Because the macro code itself is not distributed in `build/web/`, they do not
create browser-distribution notice requirements.

## JavaScript and Node.js build tools

Browser source imports no npm package. All npm packages installed through
`package.json` serve development, building or testing:

- Vite and Rolldown run the development server, transform TypeScript and
  bundle production files.
- TypeScript performs strict type checking without emitting JavaScript.
- Playwright drives headless Chromium for the production-preview and
  development-server browser tests.
- Supporting packages such as PostCSS, `source-map-js`, `nanoid`, `fdir`,
  `picomatch`, `tinyglobby`, `picocolors` and `@types/estree` provide CSS
  handling, source maps, identifiers, file matching and terminal formatting
  to those tools.
- Platform-specific binary packages (for example Linux x64 builds of Rolldown
  and the TypeScript compiler) run on the build host. Packages for
  other operating systems and CPU architectures are not installed or
  executed on this platform.

These packages and their licences apply to development and CI machines. None
of their code is imported by browser modules or distributed in `build/web/`.

## Nix development toolchain

`flake.nix` declares a `nixpkgs` flake input for the same nixpkgs revision in the
`26.11` release series as the previous pinned release archive. The committed
`flake.lock` locks its exact revision and integrity hash, so `nix develop`
reproduces the same toolchain. The shell supplies the Rust compiler and Cargo,
`rustfmt`, Clippy, the LLD linker, `wasm-bindgen-cli`, Node.js with npm, and
Chromium.

Two toolchain constraints affect the project beyond ordinary build use:

- `wasm-bindgen-cli` generates JavaScript that must match the `wasm-bindgen`
  crate linked into WASM. Both are pinned to `0.2.130` so the CLI and crate
  versions cannot diverge.
- Playwright uses the Nix Chromium binary through
  `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` with
  `PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1`. This keeps browser downloads out of
  project checks and tests the browser version selected by Nix.

The compilers, linkers, Node.js, Nix and Chromium run only on the development
or test machine. They are not bundled with the application; only the Rust
runtime pieces they link into WASM are delivered, as listed above.

## Licence and notice consequences

The delivered application uses only permissive third-party licences. Where a
package offers a choice between MIT and Apache-2.0, or between Unlicense and
MIT (`memchr`), this distribution chooses the MIT option and includes the MIT
permission text and copyright notices.

`compiler_builtins` has broader bundled-licence material than the other
packages. Its packaged `LICENSE.txt` combines MIT, Apache-2.0 WITH
LLVM-exception and MIT or Apache-2.0 terms and includes `libm` and compiler-rt
attribution material. For that reason `THIRD_PARTY_NOTICES.md` reproduces its
complete licence text, the `libm` MIT attribution and the compiler-rt credits,
in addition to the common MIT notice used by the other components.

`THIRD_PARTY_NOTICES.md` identifies the covered package versions as part of
the licence attribution. Keep that file with every distribution of
`build/web/`. Development-only and build-only packages require no browser
notice file because their code is not distributed in the application.
