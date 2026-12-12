# Build + run environment for the vortex pipeline (Dec 10): rustup (for the
# toolchains), gdb (oracle_run.sh), python3, the C libraries / tools the 33
# apps' build scripts look for, and the workloads' host tools.
{ pkgs ? import <nixpkgs> {} }:
pkgs.mkShell {
  buildInputs = with pkgs; [
    rustup gdb python3 git gnumake gcc cmake perl pkg-config protobuf
    openssl sqlite nettle gmp curl libxml2 libunwind zlib xz bzip2 zstd
    llvmPackages.libclang clang capnproto
    fontconfig freetype expat
    erlang nodejs nmap util-linux
  ];
  # bindgen (libxml, nettle-sys): the C library headers for libclang
  nativeBuildInputs = [ pkgs.rustPlatform.bindgenHook ];
  LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
}
