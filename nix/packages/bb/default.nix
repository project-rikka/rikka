{
  lib,
  buildGoModule,
  fetchFromGitHub,
  bazel-buildtools,
  protobuf,
  protoc-gen-go,
  protoc-gen-go-grpc,
  protoc-gen-go-vtproto,
  python3,
}:

# BuildBuddy's CLI cut down to Remote Bazel (`bb remote`), patched so it never starts or downloads
# Bazel here, downloads only what a command asks for, brings a run's artifacts and source changes
# back and runs fetched programs under a wrapper. `main.go` replaces upstream's `cli/cmd/bb`, whose
# other commands need code only BuildBuddy's own Bazel build can link.
let
  revision = "3a7ef7e1f8ccaa95d816f209894d5fdb776ac92e";

  buildbuddy = fetchFromGitHub {
    owner = "buildbuddy-io";
    repo = "buildbuddy";
    rev = revision;
    hash = "sha256-N8U/KI4G7pZTwQ1xeLtVr2D2JNbxXc7xiqaGUO900Qg=";
  };

  googleapis = fetchFromGitHub {
    owner = "googleapis";
    repo = "googleapis";
    rev = "7d7ee2b7e041e28a3f207fd77180133f0701b9e3";
    sparseCheckout = [
      "google/api"
      "google/longrunning"
      "google/rpc"
    ];
    hash = "sha256-h0izP38bjo9G2/bEGrFUTA2B6nWM5+FnEJU4mOhJZmo=";
  };

  vtprotobuf = fetchFromGitHub {
    owner = "planetscale";
    repo = "vtprotobuf";
    rev = "79df5c4772f27b4e08f9612d045e1e1b21ac963a";
    sparseCheckout = [ "include" ];
    hash = "sha256-9LC1JDrhl0A+L6cWguLngoVq/SoDYgSGlLoeBiBhLag=";
  };

  clientModel = fetchFromGitHub {
    owner = "prometheus";
    repo = "client_model";
    rev = "v0.6.2";
    sparseCheckout = [ "io" ];
    hash = "sha256-LdOnHTG5/YuHbYi2K3l/xy7fmVF1YvNk442liQCFVoU=";
  };

  kythe = fetchFromGitHub {
    owner = "buildbuddy-io";
    repo = "kythe";
    rev = "v0.0.72";
    sparseCheckout = [ "kythe/proto" ];
    hash = "sha256-ei+Wzs/0LsUmsWSLyO501bohlWawUe+MJFeA5uSikyg=";
  };

  includes = [
    googleapis
    "${vtprotobuf}/include"
    clientModel
    kythe
  ];

  version = "0-unstable-2026-12-10";

  protos = "python3 protos.py --source buildbuddy ${
    lib.concatMapStringsSep " " (include: "--include ${include}") includes
  }";

  generate = ''
    ${protos}
    mkdir -p cmd/protoc-gen-go-vtproto-view
    cp buildbuddy/tools/protoc-gen-go-vtproto-view/main.go cmd/protoc-gen-go-vtproto-view/
    GOFLAGS=-mod=mod go build -o "$TMPDIR/protoc-gen-go-vtproto-view" ./cmd/protoc-gen-go-vtproto-view
    ${protos} --view-plugin "$TMPDIR/protoc-gen-go-vtproto-view"
    echo ${version} > buildbuddy/cli/version/version.txt
    echo ${revision} > buildbuddy/server/version/commit.txt
  '';
in
buildGoModule {
  pname = "bb";
  inherit version;

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./go.mod
      ./go.sum
      ./main.go
      ./protos.py
    ];
  };

  # BuildBuddy asks for the newest Go patch release; any Go of the same minor version builds it.
  prePatch = ''
    cp -r ${buildbuddy} buildbuddy
    chmod -R u+w buildbuddy
    sed -i 's/^go 1\.27\.[0-9]*$/go 1.27/' buildbuddy/go.mod
  '';

  patches = lib.fileset.toList (lib.fileset.fileFilter (file: file.hasExt "patch") ./patches);

  patchFlags = [
    "-p1"
    "-d"
    "buildbuddy"
  ];

  # The module cache holds only the third-party modules, so patching or generating BuildBuddy's own
  # code, which `./buildbuddy` keeps, leaves the hash alone.
  proxyVendor = true;

  vendorHash = "sha256-oJa8Uevok387mrsDzL9ucYqE2LLxBCh1LkMQieZwb5Q=";

  overrideModAttrs = _: _: { preBuild = ""; };

  nativeBuildInputs = [
    bazel-buildtools
    protobuf
    protoc-gen-go
    protoc-gen-go-grpc
    protoc-gen-go-vtproto
    python3
  ];

  preBuild = generate;

  subPackages = [ "." ];

  env.CGO_ENABLED = 0;

  ldflags = [
    "-s"
    "-w"
  ];

  meta = {
    description = "BuildBuddy's Remote Bazel client, patched for Rikka";
    homepage = "https://github.com/buildbuddy-io/buildbuddy/tree/master/cli";
    license = lib.licenses.mit;
    mainProgram = "bb";
  };
}
