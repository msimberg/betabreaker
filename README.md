# Betabreaker

Betabreaker has a browser shell with one Rust analysis owner in a dedicated Web
Worker. The owner creates and disposes empty analysis sessions. Later analysis
operations are outside the current implementation.

## Setup

Install Nix, then run these commands in the repository root:

```sh
nix-shell --run 'npm ci'
```

The shell pins the Rust, WebAssembly, Node.js, and Chromium tools with the Nix
release URL and tree hash in `shell.nix`. It disables Playwright browser
downloads and selects the Chromium executable from the same Nix package.

## Run the application

```sh
nix-shell
npm run dev
```

Open `http://127.0.0.1:5173`. Create and dispose an empty session to check the
worker boundary. The server fails if port 5173 is in use.

Build and serve the production files with:

```sh
nix-shell --run 'npm run build'
nix-shell --run 'npm run preview'
```

Open `http://127.0.0.1:4173`. The preview server also requires a free strict
port.

## Check the implementation

Run all checks from a clean `build/` directory:

```sh
nix-shell --run 'npm run check'
```

The individual commands are:

```sh
nix-shell --run 'cargo fmt --all -- --check'
nix-shell --run 'npm run check:rust'
nix-shell --run 'npm run test:unit'
nix-shell --run 'npm run check:ts'
nix-shell --run 'npm run build'
nix-shell --run 'npm run test:browser'
nix-shell --run 'npm run test:browser:dev'
```

`npm run test:browser` builds the application before Playwright starts and stops
its preview server. `npm run test:browser:dev` independently starts and stops
the development server. Both use headless Chromium and run serially.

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

`docs/architecture.md` describes the implemented boundaries.
`docs/dependencies.md` records package evidence and delivered notices.
