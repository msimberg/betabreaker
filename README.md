# betabreaker

betabreaker is a browser application for analyzing bouldering video.
It turns video into a 3D model of a wall and its routes, plans climbing
movements and assesses route difficulty. It also keeps a history of attempts
and tailors analysis to individual climbers. Processing runs locally.

The first proof of concept (POC) covers a selected local video of a static
indoor bouldering wall. It exposes incomplete 3D scene snapshots during
processing, identifies holds and routes, accepts user corrections and creates
bounded four-limb quasi-static beta plans.

The current implementation is a browser shell with one Rust analysis owner
compiled to WebAssembly (WASM) in a dedicated Web Worker. It creates and
disposes analysis sessions, decodes a selected local video into canonical
display frames, and shows the video and decoded frame metadata. Reconstruction
and route analysis are not implemented yet.

## Documentation

- [Climbing research](docs/research/literature.md): climbing vision,
  biomechanics, grading and beta planning.
- [Technology research](docs/research/technology.md): implementation
  technologies, licences and measured capabilities.
- [Architecture](docs/architecture.md): the implemented system.
- [Architecture decisions](docs/decisions/README.md): choices and their
  rationale.

## Setup

Install Nix, then run these commands in the repository root:

```sh
nix develop --command npm ci
```

The development shell pins the Rust, WebAssembly, Node.js, and Chromium tools
with the `inputs.nixpkgs` pin in `flake.nix` and the committed `flake.lock`,
which locks its exact revision and integrity hash. It disables Playwright
browser downloads and selects the Chromium executable from the same Nix
package.

## Run the application

```sh
nix develop
npm run dev
```

Open `http://127.0.0.1:5173`. Create and dispose an empty session to check the
worker boundary. The server fails if port 5173 is in use.

Build and serve the production files with:

```sh
nix develop --command npm run build
nix develop --command npm run preview
```

Open `http://127.0.0.1:4173`. The preview server also requires a free strict
port.

## Check the implementation

GitHub Actions runs the repository checks on pushes to `main` and on pull
requests. The `CI` workflow cleans `build/`, restores the Cargo and npm caches,
and runs `npm run check:steps` inside the pinned Nix development shell. Local
`npm run check` still cleans `build/` and then runs `npm run check:steps`.

Run all checks from a clean `build/` directory:

```sh
nix develop --command npm run check
```

The individual commands are:

```sh
nix develop --command cargo fmt --all -- --check
nix develop --command npm run check:rust
nix develop --command npm run test:unit
nix develop --command npm run build:fixtures
nix develop --command npm run check:ts
nix develop --command npm run build
nix develop --command npm run test:browser
nix develop --command npm run test:browser:dev
```

`npm run test:browser` builds the application before Playwright starts and stops
its preview server. `npm run test:browser:dev` independently starts and stops
the development server. Both use headless Chromium. Preview tests run with two
workers, and dev tests run serially.

`npm run test:unit` and `npm run test:browser` regenerate deterministic synthetic
fixtures in `build/fixtures/` before they run tests. Use
`nix develop --command npm run build:fixtures` to regenerate them directly.

To use an installed Chromium outside the Nix shell, provide an absolute path:

```sh
PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/absolute/path/to/chromium npm run test:browser
```

Remove only the generated root `build/` directory with:

```sh
npm run clean
```

## Source and generated files

Application source is in `app/`, Rust crates are in `crates/`, and tests are in
`tests/`. Cargo, generated WebAssembly bindings, Vite caches, web output, and
browser-test output go below `build/`. Dependencies go in `node_modules/`.
Git ignores these generated and installed paths.

`build/fixtures/` holds generated synthetic fixtures and golden files. Git
ignores this directory and its contents.

Inspect a caller-supplied local video manually with:

```sh
npm run inspect:real-wall -- --input <ignored-video-path> --metadata <ignored-metadata-path>
```

Both paths must resolve inside this repository, be ignored by Git, be untracked,
and not be symbolic links. The command verifies read access and container
metadata: path, byte size, format, dimensions, duration, and SHA-256. It writes
only one local JSON metadata file atomically. It creates no derived media,
downloads nothing, and never bundles video into `build/web/`. It does not test
decoding or suitability for reconstruction or mapping stages. The reported
duration is the container `mvhd` duration. Edit-list composition is not applied.

Multiple routes and the absence of people are unverified user reports. Testing
permission or the absence of people never establishes distribution permission.

`docs/dependencies.md` explains delivered and build-only dependencies and their
licence and notice obligations.
