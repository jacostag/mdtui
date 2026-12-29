{
  description = "Mdtui — fast terminal Markdown viewer & searcher built with Ratatui, fff-search, Kitty OSC 66/graphics, folding, and Harper";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;
      pkgsFor = system: import nixpkgs { inherit system; };
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = pkgsFor system;
        in
        {
          mdtui = pkgs.rustPlatform.buildRustPackage {
            pname = "mdtui";
            version = "0.6.0";
            src = self;

            cargoLock = {
              lockFile = ./Cargo.lock;
              outputHashes = {
                "fff-search-0.12.1" = "sha256-6vaemVzF/7T2O5q2aZxHT7g9TgHNZdX2vqumYr36/DI=";
              };
            };

            nativeBuildInputs = with pkgs; [
              cmake
              pkg-config
            ];

            buildInputs = with pkgs; [
              openssl
              libx11
              libxcb
            ];

            postInstall = ''
              install -Dm644 packaging/mdtui.desktop "$out/share/applications/mdtui.desktop"
              install -Dm644 assets/icons/mdtui-256.png "$out/share/icons/hicolor/256x256/apps/mdtui.png"
              install -Dm644 assets/icons/mdtui-64.png "$out/share/icons/hicolor/64x64/apps/mdtui.png"
              install -Dm644 README.md "$out/share/doc/mdtui/README.md"
              install -Dm644 config.example.toml "$out/share/doc/mdtui/config.example.toml"
            '';

            meta = with pkgs.lib; {
              description = "Fast terminal Markdown viewer & searcher built in Rust with Ratatui, fff-search, Kitty graphics & OSC 66 text sizing, folding, themes, and Harper";
              homepage = "https://github.com/jacostag/mdtui";
              license = licenses.gpl3Plus;
              platforms = platforms.linux;
              mainProgram = "mdtui";
            };
          };

          default = self.packages.${system}.mdtui;
        });

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.mdtui}/bin/mdtui";
        };
      });

      devShells = forAllSystems (system:
        let
          pkgs = pkgsFor system;
        in
        {
          default = pkgs.mkShell {
            nativeBuildInputs = with pkgs; [
              cargo
              rustc
              clippy
              cmake
              pkg-config
            ];

            buildInputs = with pkgs; [
              openssl
              libx11
              libxcb
            ];
          };
        });
    };
}
