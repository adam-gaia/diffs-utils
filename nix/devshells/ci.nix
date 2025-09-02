{
  flake,
  pkgs,
  perSystem,
}:
pkgs.mkShellNoCC {
  packages = [
    flake.packages.default # Add bins from helper crates # TODO: stop those crates from being included in main package so consumers don't have them
    perSystem.flake-ci.default
    pkgs.cachix
  ];
}
