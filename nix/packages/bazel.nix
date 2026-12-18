{ bazel_9, fetchzip }:

# Bazel 9.4 no longer stalls every running action when the first lost input is rewound
# (bazelbuild/bazel#32239); nixpkgs still builds 9.3.3, so this builds 9.4 with nixpkgs' recipe.
# 9.4 overrides grpc itself, so nixpkgs' grpc patch joins that override instead of adding a second.
# Return to plain `bazel_9` once nixpkgs reaches 9.4.0.
let
  version = "9.4.0rc2";
in
(bazel_9.override { inherit version; }).overrideAttrs {
  src = fetchzip {
    url = "https://github.com/bazelbuild/bazel/releases/download/${version}/bazel-${version}-dist.zip";
    hash = "sha256-6ck+Pixoyx+lcOthhcEqGGxTE4vh8aiUKJmgpUc9Dhc=";
    stripRoot = false;
  };

  postPatch = ''
    substituteInPlace MODULE.bazel \
      --replace-fail '
    single_version_override(
        module_name = "grpc",
        patches = ["//third_party:grpc.patch"],
        patch_strip = 1,
    )' "" \
      --replace-fail '"//third_party:grpc-cf-event-engine-layering.patch",' \
        '"//third_party:grpc-cf-event-engine-layering.patch", "//third_party:grpc.patch",'
  '';
}
