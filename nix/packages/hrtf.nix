{
  fetchurl,
  python3,
  runCommand,
  unzip,
}:

let
  archive = fetchurl {
    url = "https://zenodo.org/records/12092466/files/D1_HRIR_SOFA.zip?download=1";
    name = "SADIE-II-D1_HRIR_SOFA.zip";
    hash = "sha256-NmMh+njyEbrMDsa+qWcBYlsZal21TsFnSLDqsLlwX3U=";
  };

  license = fetchurl {
    url = "https://zenodo.org/records/12092466/files/LICENSE.txt?download=1";
    name = "SADIE-II-LICENSE.txt";
    hash = "sha256-SbvpEU5JIU3yzMMkyzrI0dGqHDoJR/lMKGdl6GZHsy4=";
  };

  converter = python3.withPackages (packages: [
    packages.h5py
    packages.numpy
    packages.scipy
  ]);
in
runCommand "rikka-hrtf-sadie-ii-d1"
  {
    nativeBuildInputs = [
      converter
      unzip
    ];
  }
  ''
    unzip -q -j ${archive} 'D1_HRIR_SOFA/D1_48K_24bit_256tap_FIR_SOFA.sofa' -d "$TMPDIR"
    mkdir -p $out/share/rikka/hrtf
    python3 ${./hrtf-table.py} "$TMPDIR/D1_48K_24bit_256tap_FIR_SOFA.sofa" $out/share/rikka/hrtf/sadie-ii-d1.rhrtf
    cp ${license} $out/share/rikka/hrtf/LICENSE.txt
    cat > $out/share/rikka/hrtf/NOTICE <<'EOF'
    sadie-ii-d1.rhrtf is converted from the SADIE II Database, subject D1 (Neumann KU100),
    D1_48K_24bit_256tap_FIR_SOFA.sofa, https://doi.org/10.5281/zenodo.12092466
    Copyright 2018, University of York (AudioLab, Department of Electronic Engineering).
    Licensed under the Apache License, Version 2.0 (LICENSE.txt). Converted to Rikka's HRIR
    table: the responses are unchanged; directions, onsets and a triangulation were added.
    EOF
  ''
