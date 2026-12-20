pkgs:

let
  inherit (pkgs)
    font-awesome
    inter
    jetbrains-mono
    material-symbols
    noto-fonts
    noto-fonts-cjk-sans
    noto-fonts-color-emoji
    ;

  symbols = [
    font-awesome
    material-symbols
  ];

  all = [
    font-awesome
    inter
    jetbrains-mono
    material-symbols
    noto-fonts
    noto-fonts-cjk-sans
    noto-fonts-color-emoji
  ];
in
{
  inherit all symbols;

  desktop = builtins.filter (font: !(builtins.elem font symbols)) all;
}
