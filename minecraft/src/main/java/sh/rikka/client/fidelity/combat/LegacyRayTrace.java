package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.util.Mth;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.BaseFireBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.BubbleColumnBlock;
import net.minecraft.world.level.block.LiquidBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

final class LegacyRayTrace {
	private static final Direction[] FACES = {Direction.WEST, Direction.EAST, Direction.DOWN, Direction.UP, Direction.NORTH, Direction.SOUTH};
	private static final double PARALLEL_EPSILON = 1.0E-7F;
	private static final int TRAVERSAL_STEPS = 200;
	private static final double UNREACHED = 999.0;
	private static final double ZERO_STEP = -1.0E-4;

	private LegacyRayTrace() {
	}

	static @Nullable BlockHitResult traceBlocks(Level level, CollisionContext context, Vec3 start, Vec3 end) {
		int endX = Mth.floor(end.x);
		int endY = Mth.floor(end.y);
		int endZ = Mth.floor(end.z);
		int x = Mth.floor(start.x);
		int y = Mth.floor(start.y);
		int z = Mth.floor(start.z);
		BlockPos pos = new BlockPos(x, y, z);
		BlockState state = level.getBlockState(pos);
		if (stopsRay(state)) {
			BlockHitResult hit = hitBlock(state, level, context, pos, start, start, end);
			if (hit != null) {
				return hit;
			}
		}
		boolean skipsZeroSteps = ServerVersion.newerThan(ProtocolVersion.v1_7_6);
		BlockHitResult lastPassable = null;
		Vec3 point = start;
		for (int remaining = TRAVERSAL_STEPS; remaining >= 0; remaining--) {
			if (x == endX && y == endY && z == endZ) {
				return lastPassable;
			}
			double boundaryX = endX > x ? x + 1.0 : x;
			double boundaryY = endY > y ? y + 1.0 : y;
			double boundaryZ = endZ > z ? z + 1.0 : z;
			double dx = end.x - point.x;
			double dy = end.y - point.y;
			double dz = end.z - point.z;
			double fractionX = endX == x ? UNREACHED : (boundaryX - point.x) / dx;
			double fractionY = endY == y ? UNREACHED : (boundaryY - point.y) / dy;
			double fractionZ = endZ == z ? UNREACHED : (boundaryZ - point.z) / dz;
			if (skipsZeroSteps) {
				fractionX = fractionX == 0.0 ? ZERO_STEP : fractionX;
				fractionY = fractionY == 0.0 ? ZERO_STEP : fractionY;
				fractionZ = fractionZ == 0.0 ? ZERO_STEP : fractionZ;
			}
			Direction face;
			if (fractionX < fractionY && fractionX < fractionZ) {
				face = endX > x ? Direction.WEST : Direction.EAST;
				point = new Vec3(boundaryX, point.y + dy * fractionX, point.z + dz * fractionX);
			} else if (fractionY < fractionZ) {
				face = endY > y ? Direction.DOWN : Direction.UP;
				point = new Vec3(point.x + dx * fractionY, boundaryY, point.z + dz * fractionY);
			} else {
				face = endZ > z ? Direction.NORTH : Direction.SOUTH;
				point = new Vec3(point.x + dx * fractionZ, point.y + dy * fractionZ, boundaryZ);
			}
			x = Mth.floor(point.x) - (face == Direction.EAST ? 1 : 0);
			y = Mth.floor(point.y) - (face == Direction.UP ? 1 : 0);
			z = Mth.floor(point.z) - (face == Direction.SOUTH ? 1 : 0);
			pos = new BlockPos(x, y, z);
			state = level.getBlockState(pos);
			if (stopsRay(state)) {
				BlockHitResult hit = hitBlock(state, level, context, pos, start, point, end);
				if (hit != null) {
					return hit;
				}
			} else {
				lastPassable = BlockHitResult.miss(point, face, pos);
			}
		}
		return lastPassable;
	}

	static @Nullable Vec3 clip(AABB box, Vec3 from, Vec3 to) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return box.clip(from, to).orElse(null);
		}
		Intercept intercept = intercept(box, from, to);
		return intercept == null ? null : intercept.point();
	}

	static boolean contains(AABB box, Vec3 point) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return box.contains(point);
		}
		return point.x > box.minX && point.x < box.maxX && point.y > box.minY && point.y < box.maxY && point.z > box.minZ && point.z < box.maxZ;
	}

	private static boolean stopsRay(BlockState state) {
		Block block = state.getBlock();
		return !state.isAir() && !(block instanceof BaseFireBlock) && !(block instanceof LiquidBlock) && !(block instanceof BubbleColumnBlock);
	}

	private static @Nullable BlockHitResult hitBlock(BlockState state, Level level, CollisionContext context, BlockPos pos, Vec3 start, Vec3 point, Vec3 end) {
		VoxelShape shape = state.getShape(level, pos, context);
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return level.clipWithInteractionOverride(start, end, pos, shape, state);
		}
		Vec3 localFrom = point.subtract(pos.getX(), pos.getY(), pos.getZ());
		Vec3 localTo = end.subtract(pos.getX(), pos.getY(), pos.getZ());
		BlockHitResult farthestFromEnd = null;
		double farthestDistance = 0.0;
		for (AABB box : shape.toAabbs()) {
			Intercept intercept = intercept(box, localFrom, localTo);
			if (intercept == null) {
				continue;
			}
			Vec3 location = intercept.point().add(pos.getX(), pos.getY(), pos.getZ());
			double distance = location.distanceToSqr(end);
			if (distance > farthestDistance) {
				farthestFromEnd = new BlockHitResult(location, intercept.face(), pos, false);
				farthestDistance = distance;
			}
		}
		return farthestFromEnd;
	}

	private static @Nullable Intercept intercept(AABB box, Vec3 from, Vec3 to) {
		Intercept nearest = null;
		for (Direction face : FACES) {
			Direction.Axis axis = face.getAxis();
			double plane = face.getAxisDirection() == Direction.AxisDirection.NEGATIVE ? box.min(axis) : box.max(axis);
			Vec3 point = pointAt(from, to, axis, plane);
			if (point != null && withinFace(box, point, axis) && (nearest == null || from.distanceToSqr(point) < from.distanceToSqr(nearest.point()))) {
				nearest = new Intercept(point, face);
			}
		}
		return nearest;
	}

	private static @Nullable Vec3 pointAt(Vec3 from, Vec3 to, Direction.Axis axis, double plane) {
		double dx = to.x - from.x;
		double dy = to.y - from.y;
		double dz = to.z - from.z;
		double along = axis.choose(dx, dy, dz);
		if (along * along < PARALLEL_EPSILON) {
			return null;
		}
		double fraction = (plane - from.get(axis)) / along;
		return fraction < 0.0 || fraction > 1.0 ? null : new Vec3(from.x + dx * fraction, from.y + dy * fraction, from.z + dz * fraction);
	}

	private static boolean withinFace(AABB box, Vec3 point, Direction.Axis axis) {
		for (Direction.Axis other : Direction.Axis.VALUES) {
			if (other != axis && (point.get(other) < box.min(other) || point.get(other) > box.max(other))) {
				return false;
			}
		}
		return true;
	}

	private record Intercept(Vec3 point, Direction face) {
	}
}
