{
  runCommand,
  steam,
  writeShellScript,
}:

let
  host = steam.buildRuntimeEnv {
    pname = "rikka-windows-host";
    version = "1";
    extraPkgs = pkgs: [ pkgs.mangohud ];
    extraLibraries = pkgs: [ pkgs.mangohud ];
    privateTmp = false;
    runScript = writeShellScript "rikka-windows-host-run" ''exec "$@"'';
  };
in
runCommand "rikka-windows-host" { } ''
  mkdir -p "$out/lib/rikka-windows-host/bin"
  ln -s ${host}/bin/rikka-windows-host "$out/lib/rikka-windows-host/bin/rikka-windows-host"
''
