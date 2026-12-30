# Dependency evidence

## Scope and evidence

This inventory covers tools for the initial worker foundation, packages installed
x64 build, code linked into `build/wasm/analysis_bg.wasm`, and code emitted into
`build/web/`. Development tools are not included in the browser application
unless an entry below explicitly identifies delivered content.

The evidence commands are:

```sh
npm ls --all
cargo metadata --locked
nix-shell --run 'rustc --version --verbose'
nix-shell --run 'cargo --version --verbose'
nix-shell --run 'find "$(rustc --print target-libdir --target wasm32-unknown-unknown)" -maxdepth 1 -type f -print'
find build/wasm build/web -type f -print
strings build/wasm/analysis_bg.wasm
```

`package-lock.json` supplies npm registry URLs, integrity hashes, exact resolved
versions, and package licence fields. `Cargo.lock` supplies crates.io checksums
for ordinary Cargo packages. Licence files in `node_modules/` and the
project-local Cargo registry provide the licence evidence described below.
Optional npm packages for other operating systems and CPU architectures remain
locked but are not installed or used by this build.

## Delivered code and generated content

The production output contains the application HTML, its main and worker
modules, generated `analysis.js`, declarations, and `analysis_bg.wasm`. It has
no npm import or Vite helper module. The main and worker modules contain only
project code. The following entries cover the remaining delivered code.

| Component and exact version | Upstream provenance | Licence and evidence | Delivered role and notice |
| --- | --- | --- | --- |
| `analysis` and `analysis-wasm` 0.1.0 | Local `crates/analysis/` and `crates/analysis-wasm/` | Project source; no external package licence claimed | Native owner and adapter in the WASM binary |
| `wasm-bindgen` 0.2.130, upstream commit `c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2` | <https://github.com/rustwasm/wasm-bindgen/tree/c93b8ae848d4d9e6beaeaf9516e18a7cadd818a2> and `Cargo.lock` | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Adapter runtime in WASM and generated `analysis.js`. The MIT notice is included. |
| `cfg-if` 1.0.5 | <https://crates.io/crates/cfg-if/1.0.5> and `Cargo.lock` | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Compile-time configuration for `wasm-bindgen`. No distinct runtime symbol was found; the shared MIT notice is retained for completeness. |
| Rust `core`, `alloc`, `std`, and `panic_abort` 1.99.1, commit `58cf8f9c35b355199727627d07ae34a4e2846d67` | <https://github.com/rust-lang/rust/tree/58cf8f9c35b355199727627d07ae34a4e2846d67> and the pinned Nix rustc | MIT OR Apache-2.0; upstream `LICENSE-MIT` and `LICENSE-APACHE` | Statically linked Rust runtime. The Rust Project Contributors MIT notice is included. |
| `compiler_builtins` 0.1.160, commit `b6e15ef6c9c250f29a87d08ab1a62c1374558fe5` | <https://github.com/rust-lang/compiler-builtins/tree/b6e15ef6c9c250f29a87d08ab1a62c1374558fe5> and rustc sysroot | MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0); packaged `LICENSE.txt` | Compiler intrinsics statically linked by rustc. Its complete licence and attribution text is included. |
| `dlmalloc` 0.2.14, commit `f2c9f2b0c356e173b34c902f74641b8b3aeffb22` | <https://github.com/alexcrichton/dlmalloc-rs/tree/f2c9f2b0c356e173b34c902f74641b8b3aeffb22> and rustc sysroot | MIT OR Apache-2.0; packaged `LICENSE-MIT` and `LICENSE-APACHE` | Statically linked allocator. The Alex Crichton MIT notice is included. |

The delivered WASM has `alloc`, `core`, `std`, `wasm_bindgen`, and `dlmalloc`
symbols. It contains the source path `/rust/deps/dlmalloc-0.2.14/src/dlmalloc.rs`.
Its `__rust_start_panic` and `__rust_abort` symbols agree with the release
profile's `panic = "abort"` setting. The sysroot examination found
`libcompiler_builtins-f9d2267c3cbb89c0.rlib` and
`libpanic_abort-98f65fcb3f365b06.rlib`. These are toolchain components, not
Cargo manifest dependencies.

The target directory also contains `hashbrown` 0.17.1, `libc` 0.2.189,
`cfg-if` 1.0.4, and support libraries listed in the upstream `library/Cargo.lock`.
Their presence in the full sysroot does not establish that all their code is in
this small WASM binary. No corresponding symbols were found in the emitted
artifact, so they are not listed as separately delivered code. No `NOTICE` file
was found in the delivered Rust or wasm-bindgen package sources. The dual MIT or
Apache-2.0 packages use the MIT option for this distribution.

`THIRD_PARTY_NOTICES.md` contains the required delivered-path texts. Keep that
file with distributions of the generated application.

## Ordinary Cargo build dependencies

These packages execute while compiling procedural macros. They are present in
`Cargo.lock` but are not linked into the browser WASM as their own runtime
crates. `wasm-bindgen-shared` also supplies data used by the macro and build
process.

| Packages and versions | Provenance and licence evidence | Role |
| --- | --- | --- |
| `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared` 0.2.130 | crates.io packages in `Cargo.lock`; MIT OR Apache-2.0 | Build-time binding generation |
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
installed, including Sass, Less, Stylus, Lightning CSS, and YAML support. This shell
does not use those integrations.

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
