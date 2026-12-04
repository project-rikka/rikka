package sh.rikka.client.mods.visual;

import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.ui.Smoothed;

final class OutlineGlide {
	private static final float GLIDE_MILLIS = 40.0F;
	private static final float SETTLED = 1.0E-4F;
	private static final double MAX_GLIDE_DISTANCE = 8.0;

	private final Smoothed[] offsets = new Smoothed[6];
	private @Nullable AABB target;

	OutlineGlide() {
		for (int index = 0; index < this.offsets.length; index++) {
			this.offsets[index] = new Smoothed(GLIDE_MILLIS, SETTLED, 0.0F);
		}
	}

	Morph follow(AABB bounds, boolean animated) {
		AABB previous = this.target;
		if (previous == null || !animated || previous.getCenter().distanceTo(bounds.getCenter()) > MAX_GLIDE_DISTANCE) {
			for (Smoothed offset : this.offsets) {
				offset.snap(0.0F);
			}
		} else if (!previous.equals(bounds)) {
			double[] shown = corners(shown(previous));
			double[] next = corners(bounds);
			for (int index = 0; index < this.offsets.length; index++) {
				this.offsets[index].snap((float) (shown[index] - next[index]));
			}
		}
		this.target = bounds;
		double[] next = corners(bounds);
		double[] glided = new double[next.length];
		for (int index = 0; index < next.length; index++) {
			glided[index] = next[index] + this.offsets[index].update(0.0F);
		}
		return new Morph(bounds, new AABB(glided[0], glided[1], glided[2], glided[3], glided[4], glided[5]));
	}

	void lose() {
		this.target = null;
	}

	private AABB shown(AABB target) {
		double[] corners = corners(target);
		for (int index = 0; index < corners.length; index++) {
			corners[index] += this.offsets[index].value();
		}
		return new AABB(corners[0], corners[1], corners[2], corners[3], corners[4], corners[5]);
	}

	private static double[] corners(AABB box) {
		return new double[] {box.minX, box.minY, box.minZ, box.maxX, box.maxY, box.maxZ};
	}

	record Morph(AABB from, AABB to) {
		Vec3 map(Vec3 point) {
			return new Vec3(
				axis(point.x, this.from.minX, this.from.maxX, this.to.minX, this.to.maxX),
				axis(point.y, this.from.minY, this.from.maxY, this.to.minY, this.to.maxY),
				axis(point.z, this.from.minZ, this.from.maxZ, this.to.minZ, this.to.maxZ)
			);
		}

		private static double axis(double value, double fromMin, double fromMax, double toMin, double toMax) {
			double span = fromMax - fromMin;
			if (span <= 0.0) {
				return value + toMin - fromMin;
			}
			return toMin + (value - fromMin) * (toMax - toMin) / span;
		}
	}
}
