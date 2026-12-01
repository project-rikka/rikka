{
  description = "Rikka moved to github:project-rikka/rikka";

  inputs = {
    rikka.url = "github:project-rikka/rikka";
    nixpkgs.follows = "rikka/nixpkgs";
  };

  outputs =
    { nixpkgs, rikka, ... }:
    let
      moved = ''github:project-rikka/packages has moved: set rikka.url = "github:project-rikka/rikka" in your flake.'';
    in
    {
      inherit (rikka) packages catalog templates;

      nixosModules.default = nixpkgs.lib.warn moved rikka.nixosModules.default;
    };
}
