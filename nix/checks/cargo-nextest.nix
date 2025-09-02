{
  flake,
  inputs,
  pkgs,
  system,
  ...
}: let
  crateBuilder = inputs.self.lib.mkCrateBuilder pkgs;
  commonArgs =
    crateBuilder.commonArgs
    // {
      # Add helper packages to the nextest build inputs
      nativeBuildInputs = [flake.packages.${system}.default];
    };
  cargoArtifacts = crateBuilder.cargoArtifacts;
  craneLib = crateBuilder.craneLib;

  cargo-nextest = craneLib.cargoNextest (
    commonArgs
    // {
      inherit cargoArtifacts;
      partitions = 1;
      partitionType = "count";
    }
  );
in
  cargo-nextest
