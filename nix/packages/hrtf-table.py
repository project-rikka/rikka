"""Converts a SimpleFreeFieldHRIR SOFA file into Rikka's HRIR table (RKHRTF, version 1).

Layout, all little-endian:
    magic b"RKHRTF\\0\\0", u32 version 1
    u32 sample rate, u32 measurement count M, u32 taps per ear L
    M x (f32 x, f32 y, f32 z, f32 left onset, f32 right onset)
    u32 triangle count T, T x (u32, u32, u32)
    M x (L f32 left taps, L f32 right taps)

Directions are unit vectors in the listener frame (right-handed, +X right, +Y up, -Z forward).
Taps are the measured responses unchanged; an onset is the sample at which an ear's response
first reaches a tenth of its peak, which the renderer uses to align responses before blending.
Triangles cover the sphere once, wound counter-clockwise seen from outside.
"""

import struct
import sys

import h5py
import numpy as np
from scipy.spatial import ConvexHull

MAGIC = b"RKHRTF\0\0"
VERSION = 1
ONSET = 0.1


def write_table(path, sample_rate, directions, onsets, taps, triangles):
    measurements, ears, length = taps.shape
    assert ears == 2 and directions.shape == (measurements, 3) and onsets.shape == (measurements, 2)
    with open(path, "wb") as out:
        out.write(MAGIC + struct.pack("<I", VERSION))
        out.write(struct.pack("<III", sample_rate, measurements, length))
        out.write(np.concatenate([directions, onsets], axis=1).astype("<f4").tobytes())
        out.write(struct.pack("<I", len(triangles)))
        out.write(np.asarray(triangles, dtype="<u4").tobytes())
        out.write(taps.astype("<f4").tobytes())


def listener_directions(positions):
    azimuth = np.radians(positions[:, 0])
    elevation = np.radians(positions[:, 1])
    front = np.cos(elevation) * np.cos(azimuth)
    left = np.cos(elevation) * np.sin(azimuth)
    up = np.sin(elevation)
    return np.stack([-left, up, -front], axis=1)


def onsets(responses):
    magnitudes = np.abs(responses)
    peaks = magnitudes.max(axis=2, keepdims=True)
    return np.argmax(magnitudes >= ONSET * peaks, axis=2).astype(np.float32)


def outward(directions, simplices):
    triangles = []
    for a, b, c in simplices:
        normal = np.cross(directions[b] - directions[a], directions[c] - directions[a])
        triangles.append((a, b, c) if np.dot(normal, directions[a]) > 0 else (a, c, b))
    return triangles


def main(source, target):
    sofa = h5py.File(source, "r")
    if sofa.attrs["SOFAConventions"] != b"SimpleFreeFieldHRIR":
        sys.exit("not a SimpleFreeFieldHRIR file")
    if sofa["SourcePosition"].attrs["Type"] != b"spherical":
        sys.exit("source positions are not spherical")
    if np.any(sofa["Data.Delay"][:] != 0):
        sys.exit("broadband delays are not supported")
    sample_rate = int(sofa["Data.SamplingRate"][0])
    responses = sofa["Data.IR"][:]
    directions = listener_directions(sofa["SourcePosition"][:])
    triangles = outward(directions, ConvexHull(directions).simplices)
    write_table(target, sample_rate, directions, onsets(responses), responses, triangles)
    print(f"{len(directions)} measurements, {len(triangles)} triangles, {responses.shape[2]} taps")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
