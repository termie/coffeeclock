{ pkgs, lib, config, inputs, ... }:

{
  packages = with pkgs; [ rustup cmake ninja pkg-config patchelf ];
  env.LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
  env.LD_LIBRARY_PATH = lib.makeLibraryPath [ pkgs.stdenv.cc.cc.lib pkgs.zlib ];

  # https://devenv.sh/languages/
  languages.rust.enable = true;
  languages.python = {
    enable = true;
    uv.enable = true;
    venv.enable = true;
  };
  # See full reference at https://devenv.sh/reference/options/
}
