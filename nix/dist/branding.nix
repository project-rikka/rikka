{
  runCommand,
  chafa,
  imagemagick,
  writeText,
}:

let
  icon = ./branding/rikka-icon.png;

  standing = ./branding/rikka-standing.png;

  logoColumns = 40;

  logoRows = 20;

  logo = runCommand "rikka-fetch-logo" { nativeBuildInputs = [ chafa ]; } ''
    chafa \
      --polite=on \
      --format=symbols \
      --symbols=vhalf \
      --colors=full \
      --work=9 \
      --size=${toString logoColumns}x${toString logoRows} \
      ${icon} > "$out"
  '';

  fastfetch = writeText "rikka-fastfetch.jsonc" (
    builtins.toJSON {
      "$schema" = "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json";
      logo = {
        type = "file-raw";
        source = "${logo}";
        padding = {
          top = 1;
          left = 1;
          right = 3;
        };
      };
      display = {
        separator = "  ";
        color = {
          keys = "blue";
          title = "blue";
        };
      };
      modules = [
        "title"
        "separator"
        "os"
        "host"
        "kernel"
        "uptime"
        "packages"
        "shell"
        "display"
        "de"
        "wm"
        "terminal"
        "cpu"
        "gpu"
        "memory"
        "disk"
        "locale"
        "break"
        "colors"
      ];
    }
  );

  splashWidth = 1920;

  splashHeight = 1080;

  splash = runCommand "rikkaos-boot-splash.png" { nativeBuildInputs = [ imagemagick ]; } ''
    magick \
      -size ${toString splashWidth}x${toString splashHeight} \
      gradient:'#2e3440-#3b4252' \
      \( ${standing} -resize x${toString (splashHeight - 120)} \) \
      -gravity east -geometry +180+0 -composite \
      -strip "$out"
  '';
in
{
  inherit logo fastfetch splash;

  name = "RikkaOS";

  id = "rikkaos";
}
