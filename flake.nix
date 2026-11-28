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
      wasmLdFlags = pkgs: "-C linker=${pkgs.lld}/bin/wasm-ld -C linker-flavor=wasm-ld -C panic=abort -C link-arg=--export-memory";
      wasmPkg = pkgs: pname: cargoFlags:
        pkgs.stdenv.mkDerivation {
          inherit pname;
          version = "0.0.0";
          src = ./.;
          nativeBuildInputs = [
            pkgs.rustc
            pkgs.cargo
            pkgs.lld
            pkgs.wasm-tools
            pkgs.binaryen
          ];
          dontStrip = true;
          buildPhase = ''
            runHook preBuild
            export HOME="$TMPDIR"
            export CARGO_HOME="$TMPDIR/cargo"
            export CARGO_NET_OFFLINE=true
            export RUSTFLAGS="${wasmLdFlags pkgs}"
            cargo build --offline --locked --release --target wasm32-unknown-unknown -p pdea-wasm ${cargoFlags}
            # binaryen -O3. On the ABI add path this was about 17% smaller and
            # a few percent faster, and the harness still passed.
            wasm-opt -O3 -o "$TMPDIR/pdea.opt.wasm" target/wasm32-unknown-unknown/release/pdea.wasm
            mv "$TMPDIR/pdea.opt.wasm" target/wasm32-unknown-unknown/release/pdea.wasm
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
      built = pkgs: rec {
        native = pkgs.pkgsStatic.rustPlatform.buildRustPackage {
          pname = "pdea";
          version = "0.0.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          meta.mainProgram = "pdea";
        };

        wasm = wasmPkg pkgs "pdea-wasm" "";
        wasmE12 = wasmPkg pkgs "pdea-wasm-e12" "--no-default-features --features profile-e12";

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

        check = pkgs.runCommand "pdea-check" {
          nativeBuildInputs = [ pkgs.wasmtime pkgs.wasm-tools ];
          harness = ./crates/pdea-wasm/abi-harness.wat;
        } ''
          export HOME="$TMPDIR"
          test -x ${native}/bin/pdea
          ${native}/bin/pdea selftest
          ${native}/bin/pdea about | grep -F 'PF=linux-amd64 VARIANT=musl'
          check_module() {
            local module="$1"
            local expect_exp="$2"
            wasm-tools validate "$module"
            # A `grep -q` on the printer's pipe exits at the first match and
            # SIGPIPEs wasm-tools. The builder's pipefail then reports failure
            # for a module that did export memory. Search the saved text.
            local printed
            printed="$(wasm-tools print "$module")"
            case "$printed" in
              *'(import '*)
                echo "wasm module imports a function or memory" >&2
                exit 1
                ;;
            esac
            case "$printed" in
              *'(export "memory"'*) ;;
              *)
                echo "wasm module does not export memory" >&2
                exit 1
                ;;
            esac
            local version profile selftest
            version="$(wasmtime run --invoke pdea_abi_version "$module")"
            test "$version" = "2"
            profile="$(wasmtime run --invoke pdea_profile "$module")"
            test "$profile" = "$expect_exp"
            selftest="$(wasmtime run --invoke pdea_selftest "$module")"
            test "$selftest" = "0"
            wasmtime run --preload "pdea=$module" "$harness"
            wc -c < "$module" >&2
          }
          check_module ${wasm}/lib/pdea.wasm 8
          check_module ${wasmE12}/lib/pdea.wasm 12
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
          pdea-wasm-e12 = p.wasmE12;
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
