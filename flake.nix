{
  description = "Policy-driven exact arithmetic";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # nixpkgs rustc is built with --disable-lld, so wasm-ld has to be named.
      # Panic stays unwind on the native tests so assertion failures keep a
      # message. The wasm derivations abort; they have no unwinder.
      wasmLdFlags = pkgs: "-C linker=${pkgs.lld}/bin/wasm-ld -C linker-flavor=wasm-ld -C panic=abort";
      built = pkgs: rec {
        native = pkgs.pkgsStatic.rustPlatform.buildRustPackage {
          pname = "pdea";
          version = "0.0.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          meta.mainProgram = "pdea";
        };

        wasm =
          pkgs.stdenv.mkDerivation {
            pname = "pdea-wasm";
            version = "0.0.0";
            src = ./.;
            nativeBuildInputs = [
              pkgs.rustc
              pkgs.cargo
              pkgs.lld
              pkgs.wasm-tools
            ];
            dontStrip = true;
            buildPhase = ''
              runHook preBuild
              export HOME="$TMPDIR"
              export CARGO_HOME="$TMPDIR/cargo"
              export CARGO_NET_OFFLINE=true
              export RUSTFLAGS="${wasmLdFlags pkgs}"
              cargo build --offline --locked --release --target wasm32-unknown-unknown -p pdea-wasm
              wasm-tools validate target/wasm32-unknown-unknown/release/pdea.wasm
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              mkdir -p "$out/lib"
              cp target/wasm32-unknown-unknown/release/pdea.wasm "$out/lib/pdea.wasm"
              runHook postInstall
            '';
          };

        wasi =
          let
            wasiRustc = pkgs.pkgsCross.wasi32.buildPackages.rustc;
          in
          pkgs.stdenv.mkDerivation {
            pname = "pdea-wasi";
            version = "0.0.0";
            src = ./.;
            nativeBuildInputs = [
              pkgs.cargo
              wasiRustc
              pkgs.lld
            ];
            dontStrip = true;
            buildPhase = ''
              runHook preBuild
              export HOME="$TMPDIR"
              export CARGO_HOME="$TMPDIR/cargo"
              export CARGO_NET_OFFLINE=true
              export RUSTC=${wasiRustc}/bin/rustc
              export CARGO_BUILD_TARGET=wasm32-wasip1
              export RUSTFLAGS="${wasmLdFlags pkgs}"
              cargo build --offline --locked --release -p pdea-cli
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              mkdir -p "$out/bin"
              cp target/wasm32-wasip1/release/pdea.wasm "$out/bin/pdea.wasm"
              runHook postInstall
            '';
          };

        pdea = pkgs.symlinkJoin {
          name = "pdea";
          paths = [
            native
            wasm
          ];
        };

        check = pkgs.runCommand "pdea-check" { nativeBuildInputs = [ pkgs.wasmtime pkgs.wasm-tools ]; } ''
          export HOME="$TMPDIR"
          test -x ${native}/bin/pdea
          ${native}/bin/pdea selftest
          ${native}/bin/pdea about | grep -F 'PF=linux-amd64 VARIANT=musl'
          wasm-tools validate ${wasm}/lib/pdea.wasm
          version="$(wasmtime run --invoke pdea_abi_version ${wasm}/lib/pdea.wasm)"
          test "$version" = "1"
          selftest="$(wasmtime run --invoke pdea_selftest ${wasm}/lib/pdea.wasm)"
          test "$selftest" = "0"
          ${native}/bin/pdea digest > native.digest
          wasmtime run ${wasi}/bin/pdea.wasm digest > wasi.digest
          diff -u native.digest wasi.digest
          touch "$out"
        '';
      };
    in
    {
      packages = each (
        pkgs:
        let
          p = built pkgs;
        in
        {
          default = p.pdea;
          pdea = p.pdea;
          pdea-native = p.native;
          pdea-wasm = p.wasm;
          pdea-wasi = p.wasi;
        }
      );
      checks = each (pkgs: { pdea = (built pkgs).check; });
      devShells = each (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            lld
            wasm-tools
            wasmtime
          ];
        };
      });
    };
}
