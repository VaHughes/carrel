# nixpkgs by-name package for carrel — destined for
# pkgs/by-name/ca/carrel/package.nix in a nixpkgs PR.
#
# The hash of `src` and that of `packages` are filled after each release by
# .github/workflows/publish.yml, which builds the package with them. By hand:
#   1. nix-build -E 'with import <nixpkgs> {}; callPackage ./carrel-package.nix {}'
#      with both set to lib.fakeHash fails and prints the two real ones
#      ("got: sha256-…"), one or both at a time; put them in.
#   2. Re-run to a successful build, then `./result/bin/carrel --version`.
# The toolchain's hashes change only with blood/toolchain.sha256.
# Between the release commit and the stamp, they are the previous release's.
# Submitting: copy into a nixpkgs checkout as pkgs/by-name/ca/carrel/package.nix,
# add the maintainer to maintainers/maintainer-list.nix (first PR can do both),
# commit as "carrel: init at <version>", open the PR against master.
{
  lib,
  stdenv,
  clangStdenv,
  fetchFromGitHub,
  fetchurl,
  autoPatchelfHook,
  gtk4,
  webkitgtk_6_0,
  # Also carrel-gtk, the desktop reader.
  withDesktop ? false,
}:

let
  # nixpkgs has no Blood. Its release is a program for the build only; nothing of
  # it but the standard library Carrel uses is in the result.
  bloodVersion = "0.0.25";
  toolchains = {
    x86_64-linux = {
      name = "linux-x86_64";
      sha256 = "0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84";
    };
    aarch64-linux = {
      name = "linux-arm64";
      sha256 = "68a0dd09f4386ee8a39c4120857e015fc94afa1830ca98341bb7a0fb294b2249";
    };
    aarch64-darwin = {
      name = "macos-arm64";
      sha256 = "d480f13c805a11a829297fd5dcc9cb0cef71fbcbbacae87725dd3edaabdbe566";
    };
  };
  blood = stdenv.mkDerivation {
    pname = "blood";
    version = bloodVersion;
    src =
      let
        t = toolchains.${stdenv.hostPlatform.system} or (throw "Blood has no toolchain for ${stdenv.hostPlatform.system}");
      in
      fetchurl {
        url = "https://github.com/anomalyco/blood/releases/download/v${bloodVersion}/blood-${bloodVersion}-${t.name}.tar.gz";
        inherit (t) sha256;
      };
    sourceRoot = ".";
    nativeBuildInputs = lib.optional stdenv.hostPlatform.isLinux autoPatchelfHook;
    buildInputs = [ stdenv.cc.cc.lib ];
    dontStrip = true;
    installPhase = ''
      mkdir -p $out/libexec/blood $out/bin
      cp -r . $out/libexec/blood/
      ln -s $out/libexec/blood/blood $out/bin/blood
    '';
  };
in
clangStdenv.mkDerivation (finalAttrs: {
  pname = "carrel";
  version = "2026.12.26";

  src = fetchFromGitHub {
    owner = "VaHughes";
    repo = "carrel";
    tag = "v${finalAttrs.version}";
    hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
  };

  # The Blood packages Carrel uses, so that the build needs no network.
  packages = fetchurl {
    url = "https://github.com/VaHughes/carrel/releases/download/v${finalAttrs.version}/carrel-blood-packages.tar.xz";
    hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
  };

  nativeBuildInputs = [ blood ];
  buildInputs = lib.optionals withDesktop [
    gtk4
    webkitgtk_6_0
  ];

  postPatch = "patchShebangs scripts";
  env = {
    BLOOD_TOOLCHAIN = "local";
    # Blood prefers a `clang-23` on PATH to a `clang`; here that is the one
    # without nix's wrapper, which finds no C library.
    BLOOD_CC = "${clangStdenv.cc}/bin/clang";
  };
  preBuild = ''
    export HOME=$TMPDIR/home CARREL_PACKAGES=${finalAttrs.packages}
  '';

  buildPhase = ''
    runHook preBuild
    scripts/build.sh
    ${lib.optionalString withDesktop "scripts/build.sh --desktop"}
    runHook postBuild
  '';

  doCheck = true;
  checkPhase = ''
    runHook preCheck
    scripts/test.sh ${lib.optionalString withDesktop "--desktop"}
    runHook postCheck
  '';

  installPhase = ''
    runHook preInstall
    export PREFIX=$out
    scripts/install.sh
    ${lib.optionalString withDesktop "scripts/install.sh --desktop"}
    runHook postInstall
  '';

  meta = {
    description = "Terminal markdown reader with search that survives reflow and resize";
    homepage = "https://github.com/VaHughes/carrel";
    changelog = "https://github.com/VaHughes/carrel/blob/v${finalAttrs.version}/CHANGELOG.md";
    # dist.toml has the exact expression and THIRD-PARTY-NOTICES the texts.
    # nixpkgs has no entry for FSFAP-no-warranty-disclaimer; fsfap is nearest.
    license =
      with lib.licenses;
      [
        mit
        asl20
        bsd3
        unicode-30
        unicode-dfs-2016
        fsfap
        knuth
      ]
      ++ lib.optional withDesktop ofl;
    mainProgram = "carrel";
    platforms = lib.attrNames toolchains;
    maintainers = [ ]; # add yourself: lib.maintainers.<handle>, registered in the same PR
  };
})
