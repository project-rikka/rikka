package sh.rikka.client.fidelity.collision;

import net.minecraft.core.Direction;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

public final class LegacyCollide {
	public static final float INTERSECTION_EPSILON = 0.99999F;

	private LegacyCollide() {
	}

	public static double collide(Direction.Axis axis, AABB moving, Iterable<VoxelShape> shapes, double distance) {
		Sweep sweep = new Sweep(axis, moving, distance);
		for (VoxelShape shape : shapes) {
			shape.forAllBoxes(sweep);
		}
		return sweep.distance;
	}

	private static final class Sweep implements Shapes.DoubleLineConsumer {
		private final Direction.Axis axis;
		private final AABB moving;
		private double distance;

		private Sweep(Direction.Axis axis, AABB moving, double distance) {
			this.axis = axis;
			this.moving = moving;
			this.distance = distance;
		}

		@Override
		public void consume(double minX, double minY, double minZ, double maxX, double maxY, double maxZ) {
			AABB box = this.moving;
			switch (this.axis) {
				case X -> {
					if (box.maxY > minY && box.minY < maxY && box.maxZ > minZ && box.minZ < maxZ) {
						this.distance = advance(this.distance, box.minX, box.maxX, minX, maxX);
					}
				}
				case Y -> {
					if (box.maxX > minX && box.minX < maxX && box.maxZ > minZ && box.minZ < maxZ) {
						this.distance = advance(this.distance, box.minY, box.maxY, minY, maxY);
					}
				}
				case Z -> {
					if (box.maxX > minX && box.minX < maxX && box.maxY > minY && box.minY < maxY) {
						this.distance = advance(this.distance, box.minZ, box.maxZ, minZ, maxZ);
					}
				}
			}
		}

		private static double advance(double distance, double movingMin, double movingMax, double shapeMin, double shapeMax) {
			if (distance > 0.0 && movingMax <= shapeMin) {
				double gap = shapeMin - movingMax;
				if (gap < distance) {
					return gap;
				}
			} else if (distance < 0.0 && movingMin >= shapeMax) {
				double gap = shapeMax - movingMin;
				if (gap > distance) {
					return gap;
				}
			}
			return distance;
		}
	}
}
