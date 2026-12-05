# Third-party notices

## rikka-archive: LZX and Quantum cabinet decoders

The LZX and Quantum decoders in `rikka-archive/src/reader/cab/` follow the behaviour of the
decoders in [libmspack](https://github.com/kyz/libmspack) (`lzxd.c` and `qtmd.c`): LZX frame
alignment, the delta-coded tree lengths and Intel E8 call translation, the Quantum adaptive
models, their rescaling and sort order, and the per-block trailer byte that realigns Quantum
frames. libmspack is Copyright (C) 2003-2023 Stuart Caie and is distributed under the GNU
Lesser General Public License, version 2.1, which permits its use in this GPL-3.0 project.
