{
  description = "mestro — now playing + control panel for the Music Assistant player";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    {
      nixpkgs,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll =
        f:
        builtins.listToAttrs (
          map (system: {
            name = system;
            value = f (
              import nixpkgs {
                inherit system;
              }
            );
          }) systems
        );

      # the linuxkms + winit backends dlopen these at runtime; embed their
      # store paths via rpath so no LD_LIBRARY_PATH is needed anywhere
      rpathFlags =
        pkgs:
        nixpkgs.lib.concatStringsSep " " (
          map (p: "-C link-arg=-Wl,-rpath,${(p.lib or p)}/lib") (
            with pkgs;
            [
              wayland
              libxkbcommon
              libglvnd # provides libEGL.so.1 (mesa ships only the vendor driver)
              libgbm
              mesa
              fontconfig
              udev
              seatd
              libinput
            ]
          )
        );
    in
    {
      # nix is dev setup only — no packages output. The player
      # image is built with Buildroot in a container (docs/development/building-the-image.md),
      # the aarch64 binary for live tests with plain cargo in the
      # .#pi shell.
      devShells = forAll (pkgs: {
        # fast kiosk iteration: plain `cargo build` for aarch64,
        # linked against the Buildroot toolchain + sysroot — the
        # exact libs/glibc the image ships, no pkgsCross closure.
        # Needs a built Buildroot output at $MESTRO_BUILDROOT
        # (default: output/ in this tree, built by the container —
        # docs/development/building-the-image.md).
        pi =
          let
            crossRust = pkgs.pkgsCross.aarch64-multiplatform.buildPackages;
          in
          pkgs.mkShell {
            packages = [
              crossRust.rustc
              crossRust.cargo
            ];
            shellHook = ''
              BR="''${MESTRO_BUILDROOT:-$PWD/output}"
              if [ ! -x "$BR/host/bin/aarch64-linux-gcc" ]; then
                echo "pi shell: no Buildroot toolchain at $BR — build the image once or set MESTRO_BUILDROOT" >&2
              fi
              export CARGO_BUILD_TARGET=aarch64-unknown-linux-gnu
              export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$BR/host/bin/aarch64-linux-gcc"
              export CC_aarch64_unknown_linux_gnu="$BR/host/bin/aarch64-linux-gcc"
              export AR_aarch64_unknown_linux_gnu="$BR/host/bin/aarch64-linux-ar"
              # Buildroot's pkg-config wrapper bakes in the sysroot
              export PKG_CONFIG="$BR/host/bin/pkg-config"
              export PKG_CONFIG_ALLOW_CROSS=1
              # separate target dir: no rebuild ping-pong with the host build
              export CARGO_TARGET_DIR="$PWD/target/pi"
            '';
          };
        default =
          let
            # slint-lsp must match the slint crate pin exactly — the
            # formatter and the compiler must agree on the language
            # version (Cargo.toml, the CI pins and this derivation
            # move together, see renovate.json). nixpkgs (nixos-26.11)
            # doesn't carry the current release, so wrap the official
            # release binary; CI downloads the same asset (ci.yml)
            slintLspVersion = "1.19.1";
            slintLsp = pkgs.stdenv.mkDerivation {
              pname = "slint-lsp";
              version = slintLspVersion;
              src = pkgs.fetchurl {
                url = "https://github.com/slint-ui/slint/releases/download/v${slintLspVersion}/slint-lsp-linux.tar.gz";
                sha256 = "a8a1aa5a023a3eaef4b97394db3e8037adf18a4bf14c48bf8dd961e0a0eb78ff";
              };
              nativeBuildInputs = [ pkgs.autoPatchelfHook ];
              buildInputs = with pkgs; [
                fontconfig
                freetype
                libinput
                libxkbcommon
                mesa
                stdenv.cc.cc
                systemd
              ];
              installPhase = "install -Dm755 slint-lsp $out/bin/slint-lsp";
            };
          in
          pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              rust-analyzer
              slint-viewer
              slintLsp
              # extracts the @tr strings into i18n/mestro.pot —
              # nixpkgs tracks the slint pin closely (may lag a
              # patch; the bun catalogue test pins the .pot
              # against the sources, so CI needs no extractor)
              slint-tr-extractor
              bun
              # docs site preview: `nix develop -c zensical serve`; CI pins
              # the same version (ZENSICAL_VERSION in .github/workflows/docs.yml)
              zensical
              # supply-chain checks (CI runs the same commands — see
              # .github/workflows/ci.yml)
              cargo-deny
              cargo-machete
              # formatters driven by treefmt (treefmt.toml); prettier
              # comes from web/node_modules (.bin prepended below)
              treefmt
              nixfmt
              shfmt
            ];
            shellHook = ''
              # prettier + prettier-plugin-svelte live in web/node_modules
              export PATH="$PWD/web/node_modules/.bin:$PATH"
              if git rev-parse --is-inside-work-tree >/dev/null 2>&1 \
                && [ "$(git rev-parse --show-toplevel)" = "$PWD" ]; then
                # the pre-commit hook is per-clone git config; set it
                # once, keep a custom value
                [ -z "$(git config --get core.hooksPath)" ] \
                  && git config core.hooksPath .githooks
              fi
            '';
            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = with pkgs; [
              fontconfig
              udev
              seatd
              libxkbcommon
              libinput
              libglvnd
              libgbm
              mesa
              wayland
            ];
            env.RUSTFLAGS = rpathFlags pkgs;
            env.FONTCONFIG_FILE = pkgs.writeText "mestro-fonts.conf" ''
              <?xml version="1.0"?>
              <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
              <fontconfig>
                <dir>${pkgs.noto-fonts}</dir>
                <dir>${pkgs.noto-fonts-cjk-sans}</dir>
                <dir>${pkgs.dejavu_fonts}</dir>
                <dir>${pkgs.material-symbols}</dir>
                <cachedir>/tmp/fontconfig-cache</cachedir>
              </fontconfig>
            '';
          };
      });
    };
}
