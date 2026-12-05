# Cabinet fixtures

## Made for these tests

`mszip.cab` (MSZIP) and `stored.cab` (no compression) were written by gcab 1.6 with `TZ=UTC`
from `text/lines.txt` (lines `line NNNN of the cabinet test`, 4000 and 1100 of them) and
`日本語.txt` (`こんにちは` and a newline), both dated 2024-05-06 07:08:10. They are part of this
project and share its license.

## From libmspack

`mszip_lzx_qtm.cab`, `normal_2files_2folders.cab`, `reserve_HFD.cab`, `multi_basic_pt1.cab` and
every file in `hostile/` come unchanged from `libmspack/test/test_files/cabd/` of
[libmspack](https://github.com/kyz/libmspack) by Stuart Caie and are used under the GNU Lesser
General Public License, version 2.1.

## From cabextract

`search.cab`, `large-files-cab.cab` and `encoding-sjis.cab` come unchanged from
`cabextract/test/cabs/` of the same repository and are used under the GNU General Public
License, version 3 or later. `large-files-cab.cab` was written by Microsoft's makecab (LZX,
2^21 window) around a cabinet holding three 2 GiB text files compressed with MSZIP, LZX 2^15
and LZX 2^21.
