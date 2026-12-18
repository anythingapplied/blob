{ pkgs, ... }: {
  languages.rust.enable = true;
  languages.javascript = {
    enable = true;
    npm.enable = true;
  };
  packages = [
    pkgs.sqlite
    pkgs.sqlx-cli
    pkgs.pkg-config
    pkgs.openssl
    pkgs.gcc
    pkgs.flyctl
    pkgs.tesseract
  ];
}
