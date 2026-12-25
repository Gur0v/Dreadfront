{
  description = "Everything needed to build and check Dreadfront";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
    in
    {
      devShells = nixpkgs.lib.genAttrs systems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            nativeBuildInputs = with pkgs; [
              rustup
              pkg-config
              cargo-deny
              typos
            ];

            buildInputs = [ pkgs.alsa-lib ];

            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (
              with pkgs;
              [
                vulkan-loader
                libGL
                wayland
                libxkbcommon
                libx11
                libxcursor
                libxi
                libxrandr
                alsa-lib
              ]
            );
          };
        }
      );
    };
}
