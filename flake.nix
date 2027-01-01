{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/c0e0185d28c3e3e945c9a937dc59cc1f7ea5c684";

  outputs = { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; config = {}; overlays = []; };
      rust = pkgs.rust.packages.stable;
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = [
          rust.rustc
          rust.cargo
          rust.rustfmt
          rust.clippy
          rust.rustc.llvmPackages.lld
          pkgs.wasm-bindgen-cli
          pkgs.nodejs_24
          pkgs.chromium
        ];

        env = {
          PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH = "${pkgs.chromium}/bin/chromium";
          PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
        };

        shellHook = ''
          export CARGO_HOME="''${CARGO_HOME:-$PWD/build/cargo-home}"
        '';
      };
    };
}
