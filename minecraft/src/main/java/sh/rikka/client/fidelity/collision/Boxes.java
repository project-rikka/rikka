package sh.rikka.client.fidelity.collision;

import net.minecraft.core.Direction;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class Boxes {
	private static final float CENTER = 0.5F;

	private Boxes() {
	}

	static VoxelShape box(double minX, double minY, double minZ, double maxX, double maxY, double maxZ) {
		return Shapes.box(minX, minY, minZ, maxX, maxY, maxZ);
	}

	static VoxelShape union(VoxelShape first, VoxelShape... others) {
		VoxelShape result = first;
		for (VoxelShape other : others) {
			result = Shapes.or(result, other);
		}
		return result;
	}

	static VoxelShape column(float halfWidth, float minY, float maxY) {
		return box(CENTER - halfWidth, minY, CENTER - halfWidth, CENTER + halfWidth, maxY, CENTER + halfWidth);
	}

	static VoxelShape onWall(Direction facing, float depth, float halfWidth, float minY, float maxY) {
		return switch (facing) {
			case EAST -> box(0.0F, minY, CENTER - halfWidth, depth, maxY, CENTER + halfWidth);
			case WEST -> box(1.0F - depth, minY, CENTER - halfWidth, 1.0F, maxY, CENTER + halfWidth);
			case SOUTH -> box(CENTER - halfWidth, minY, 0.0F, CENTER + halfWidth, maxY, depth);
			case NORTH -> box(CENTER - halfWidth, minY, 1.0F - depth, CENTER + halfWidth, maxY, 1.0F);
			default -> throw new IllegalArgumentException("not a horizontal direction: " + facing);
		};
	}
}
