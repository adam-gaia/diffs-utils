{
  flake,
  inputs,
  pkgs,
  system,
  ...
}: let
  inherit (pkgs) lib;
  crateBuilder = inputs.self.lib.mkCrateBuilder pkgs;
  commonArgs =
    crateBuilder.commonArgs
    // {
      # Add helper packages to the nextest build inputs
      nativeBuildInputs = [flake.packages.${system}.default];
    };

  cargoArtifacts = crateBuilder.cargoArtifacts;
  craneLib = crateBuilder.craneLib;

  craneLibLLvmTools = craneLib.overrideToolchain (
    inputs.fenix.packages.${pkgs.system}.complete.withComponents [
      "cargo"
      "llvm-tools"
      "rustc"
    ]
  );

  llvm-coverage = craneLibLLvmTools.cargoLlvmCov (
    commonArgs
    // {
      inherit cargoArtifacts;
    }
  );

  darwin = pkgs.writeShellScriptBin "unsupported" ''
    echo 'Darwin not supported for code coverage"
    exit 1
  '';

  package =
    if pkgs.stdenv.isLinux
    then llvm-coverage
    else darwin;
in
  package
