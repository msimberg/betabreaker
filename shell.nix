let
  pkgs = import (builtins.fetchTarball {
    url = "https://releases.nixos.org/nixos/26.11/nixos-26.11.3810.c0e0185d28c3/nixexprs.tar.zst";
    sha256 = "1rv149idxalhrwsj0z0hk7rbxrir7cmdrnix2mbzxwx76710r3qf";
  }) { config = {}; overlays = []; };
  rust = pkgs.rust.packages.stable;
in
pkgs.mkShell {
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

  PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH = "${pkgs.chromium}/bin/chromium";
  PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";

  shellHook = ''
    export CARGO_HOME="''${CARGO_HOME:-$PWD/build/cargo-home}"
  '';
}
