package sh.rikka.client.mods.skinlayers;

import it.unimi.dsi.fastutil.floats.FloatArrayList;
import it.unimi.dsi.fastutil.ints.IntArrayList;
import sh.rikka.client.mods.skinlayers.ShellSize.Thickness;
import sh.rikka.client.mods.skinlayers.SkinPart.Box;

final class VoxelShell {
	private static final int PIXELS_PER_BLOCK = 16;
	private static final int OPAQUE = 255;
	private static final int PRESENT = 26;
	private static final int BASE = -1;
	private static final Face[] FACES = Face.values();

	record Geometry(float[] positions, float[] u, float[] v, int[] directions) {
		int quadCount() {
			return this.directions.length;
		}
	}

	private enum Corner {
		T0(0, 0, 0),
		T1(1, 0, 0),
		T2(1, 1, 0),
		T3(0, 1, 0),
		L0(0, 0, 1),
		L1(1, 0, 1),
		L2(1, 1, 1),
		L3(0, 1, 1);

		private final int x;
		private final int y;
		private final int z;

		Corner(int x, int y, int z) {
			this.x = x;
			this.y = y;
			this.z = z;
		}
	}

	private enum Face {
		MIN_Y(0, -1, 0, 3, Corner.L1, Corner.L0, Corner.T0, Corner.T1),
		MAX_Y(0, 1, 0, 2, Corner.T2, Corner.T3, Corner.L3, Corner.L2),
		MIN_X(-1, 0, 0, 1, Corner.T0, Corner.L0, Corner.L3, Corner.T3),
		MAX_X(1, 0, 0, 0, Corner.L1, Corner.T1, Corner.T2, Corner.L2),
		MIN_Z(0, 0, -1, 5, Corner.T1, Corner.T0, Corner.T3, Corner.T2),
		MAX_Z(0, 0, 1, 4, Corner.L0, Corner.L1, Corner.L2, Corner.L3);

		private final int stepX;
		private final int stepY;
		private final int stepZ;
		private final int direction;
		private final Corner[] corners;

		Face(int stepX, int stepY, int stepZ, int direction, Corner... corners) {
			this.stepX = stepX;
			this.stepY = stepY;
			this.stepZ = stepZ;
			this.direction = direction;
			this.corners = corners;
		}
	}

	private VoxelShell() {
	}

	static Geometry build(SkinMask mask, SkinPart part, boolean slim, Thickness thickness) {
		Box box = part.box(slim);
		int width = box.width();
		int height = box.height();
		int depth = box.depth();
		int sizeX = width + 2;
		int sizeY = height + 2;
		int sizeZ = depth + 2;
		float[] planesX = planes(box.x(), width, thickness.x());
		float[] planesY = planes(box.y(), height, thickness.y());
		float[] planesZ = planes(box.z(), depth, thickness.z());
		int[] alpha = new int[sizeX * sizeY * sizeZ];
		int[] texels = new int[alpha.length];
		for (int z = 0; z < sizeZ; z++) {
			for (int y = 0; y < sizeY; y++) {
				for (int x = 0; x < sizeX; x++) {
					int cell = (z * sizeY + y) * sizeX + x;
					int texel = texel(part, box, x, y, z, sizeX, sizeY, sizeZ);
					texels[cell] = texel;
					alpha[cell] = texel < 0 ? BASE : mask.alpha(texel & 0xFF, texel >>> 8);
				}
			}
		}
		FloatArrayList positions = new FloatArrayList();
		FloatArrayList us = new FloatArrayList();
		FloatArrayList vs = new FloatArrayList();
		IntArrayList directions = new IntArrayList();
		for (int z = 0; z < sizeZ; z++) {
			for (int y = 0; y < sizeY; y++) {
				for (int x = 0; x < sizeX; x++) {
					int cell = (z * sizeY + y) * sizeX + x;
					if (alpha[cell] < PRESENT) {
						continue;
					}
					float u = ((texels[cell] & 0xFF) + 0.5F) / SkinMask.SIZE;
					float v = ((texels[cell] >>> 8) + 0.5F) / SkinMask.SIZE;
					for (Face face : FACES) {
						int neighbourX = x + face.stepX;
						int neighbourY = y + face.stepY;
						int neighbourZ = z + face.stepZ;
						if (neighbourX >= 0 && neighbourX < sizeX && neighbourY >= 0 && neighbourY < sizeY && neighbourZ >= 0 && neighbourZ < sizeZ) {
							int neighbour = alpha[(neighbourZ * sizeY + neighbourY) * sizeX + neighbourX];
							if (neighbour == BASE || neighbour == OPAQUE) {
								continue;
							}
						}
						for (Corner corner : face.corners) {
							positions.add(planesX[x + corner.x]);
							positions.add(planesY[y + corner.y]);
							positions.add(planesZ[z + corner.z]);
							us.add(u);
							vs.add(v);
						}
						directions.add(face.direction);
					}
				}
			}
		}
		return new Geometry(positions.toFloatArray(), us.toFloatArray(), vs.toFloatArray(), directions.toIntArray());
	}

	private static float[] planes(int origin, int count, float thickness) {
		float[] planes = new float[count + 3];
		planes[0] = (origin - thickness) / PIXELS_PER_BLOCK;
		for (int index = 0; index <= count; index++) {
			planes[index + 1] = (float) (origin + index) / PIXELS_PER_BLOCK;
		}
		planes[count + 2] = (origin + count + thickness) / PIXELS_PER_BLOCK;
		return planes;
	}

	private static int texel(SkinPart part, Box box, int x, int y, int z, int sizeX, int sizeY, int sizeZ) {
		int width = box.width();
		int height = box.height();
		int depth = box.depth();
		int u0 = part.textureU();
		int v0 = part.textureV();
		int column = Math.clamp(x - 1, 0, width - 1);
		int row = Math.clamp(y - 1, 0, height - 1);
		if (z == 0) {
			return pack(u0 + depth + column, v0 + depth + row);
		}
		if (z == sizeZ - 1) {
			return pack(u0 + 2 * depth + width + (width - 1 - column), v0 + depth + row);
		}
		int layer = z - 1;
		if (x == 0) {
			return pack(u0 + (depth - 1 - layer), v0 + depth + row);
		}
		if (x == sizeX - 1) {
			return pack(u0 + depth + width + layer, v0 + depth + row);
		}
		if (y == 0) {
			return pack(u0 + depth + column, v0 + (depth - 1 - layer));
		}
		if (y == sizeY - 1) {
			return pack(u0 + depth + width + column, v0 + (depth - 1 - layer));
		}
		return BASE;
	}

	private static int pack(int u, int v) {
		return v << 8 | u;
	}
}
