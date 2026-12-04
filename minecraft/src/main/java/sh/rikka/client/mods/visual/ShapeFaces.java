package sh.rikka.client.mods.visual;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.Direction;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.VoxelShape;

final class ShapeFaces {
	private static final double EPSILON = 1.0e-6;
	private static final Direction.Axis[] AXES = Direction.Axis.values();

	private ShapeFaces() {
	}

	static List<Face> of(VoxelShape shape) {
		List<AABB> boxes = shape.toAabbs();
		List<Face> faces = new ArrayList<>();
		for (int index = 0; index < boxes.size(); index++) {
			for (Direction.Axis axis : AXES) {
				for (Direction.AxisDirection sign : Direction.AxisDirection.values()) {
					expose(faces, boxes, index, axis, sign == Direction.AxisDirection.POSITIVE);
				}
			}
		}
		return faces;
	}

	private static void expose(List<Face> faces, List<AABB> boxes, int index, Direction.Axis axis, boolean positive) {
		AABB box = boxes.get(index);
		double plane = positive ? box.max(axis) : box.min(axis);
		Direction.Axis first = firstAxis(axis);
		Direction.Axis second = secondAxis(axis);
		List<Rect> rects = new ArrayList<>();
		rects.add(new Rect(box.min(first), box.max(first), box.min(second), box.max(second)));
		for (int other = 0; other < boxes.size() && !rects.isEmpty(); other++) {
			AABB neighbour = boxes.get(other);
			double touching = positive ? neighbour.min(axis) : neighbour.max(axis);
			if (other != index && Math.abs(touching - plane) < EPSILON) {
				subtract(rects, new Rect(neighbour.min(first), neighbour.max(first), neighbour.min(second), neighbour.max(second)));
			}
		}
		Direction direction = Direction.fromAxisAndDirection(axis, positive ? Direction.AxisDirection.POSITIVE : Direction.AxisDirection.NEGATIVE);
		for (Rect rect : rects) {
			faces.add(new Face(direction, plane, rect));
		}
	}

	private static void subtract(List<Rect> rects, Rect cut) {
		List<Rect> remaining = new ArrayList<>();
		for (Rect rect : rects) {
			if (cut.firstHigh <= rect.firstLow + EPSILON || cut.firstLow >= rect.firstHigh - EPSILON
				|| cut.secondHigh <= rect.secondLow + EPSILON || cut.secondLow >= rect.secondHigh - EPSILON) {
				remaining.add(rect);
				continue;
			}
			double firstLow = Math.max(rect.firstLow, cut.firstLow);
			double firstHigh = Math.min(rect.firstHigh, cut.firstHigh);
			keep(remaining, new Rect(rect.firstLow, firstLow, rect.secondLow, rect.secondHigh));
			keep(remaining, new Rect(firstHigh, rect.firstHigh, rect.secondLow, rect.secondHigh));
			keep(remaining, new Rect(firstLow, firstHigh, rect.secondLow, Math.max(rect.secondLow, cut.secondLow)));
			keep(remaining, new Rect(firstLow, firstHigh, Math.min(rect.secondHigh, cut.secondHigh), rect.secondHigh));
		}
		rects.clear();
		rects.addAll(remaining);
	}

	private static void keep(List<Rect> rects, Rect rect) {
		if (rect.firstHigh - rect.firstLow > EPSILON && rect.secondHigh - rect.secondLow > EPSILON) {
			rects.add(rect);
		}
	}

	private static Direction.Axis firstAxis(Direction.Axis normal) {
		return normal == Direction.Axis.X ? Direction.Axis.Y : Direction.Axis.X;
	}

	private static Direction.Axis secondAxis(Direction.Axis normal) {
		return normal == Direction.Axis.Z ? Direction.Axis.Y : Direction.Axis.Z;
	}

	record Rect(double firstLow, double firstHigh, double secondLow, double secondHigh) {
	}

	record Face(Direction direction, double plane, Rect rect) {
		Vec3[] corners(Vec3 origin, double offset) {
			Direction.Axis axis = this.direction.getAxis();
			boolean positive = this.direction.getAxisDirection() == Direction.AxisDirection.POSITIVE;
			double plane = this.plane + (positive ? offset : -offset);
			boolean forward = positive != (axis == Direction.Axis.Y);
			double[][] points = forward
				? new double[][] {{this.rect.firstLow, this.rect.secondLow}, {this.rect.firstHigh, this.rect.secondLow}, {this.rect.firstHigh, this.rect.secondHigh}, {this.rect.firstLow, this.rect.secondHigh}}
				: new double[][] {{this.rect.firstLow, this.rect.secondLow}, {this.rect.firstLow, this.rect.secondHigh}, {this.rect.firstHigh, this.rect.secondHigh}, {this.rect.firstHigh, this.rect.secondLow}};
			Vec3[] corners = new Vec3[points.length];
			for (int i = 0; i < points.length; i++) {
				corners[i] = switch (axis) {
					case X -> origin.add(plane, points[i][0], points[i][1]);
					case Y -> origin.add(points[i][0], plane, points[i][1]);
					case Z -> origin.add(points[i][0], points[i][1], plane);
				};
			}
			return corners;
		}
	}
}
