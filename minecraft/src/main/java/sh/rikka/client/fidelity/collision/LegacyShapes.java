package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.function.Supplier;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyShapes {
	private static volatile ShapeTable table = ShapeTable.empty(ProtocolTranslator.NATIVE);
	private static volatile @Nullable Thread bypassing;

	private LegacyShapes() {
	}

	public static @Nullable VoxelShape outline(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.outline();
	}

	public static @Nullable VoxelShape collision(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.collision();
	}

	public static @Nullable VoxelShape visual(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.visual();
	}

	public static @Nullable VoxelShape support(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.support();
	}

	public static boolean extendsBeyondBlock(VoxelShape shape) {
		for (Direction.Axis axis : Direction.Axis.values()) {
			if (shape.min(axis) < 0.0 || shape.max(axis) > 1.0) {
				return true;
			}
		}
		return false;
	}

	static VoxelShape modernOutline(BlockState state) {
		return bypass(() -> state.getShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty()));
	}

	static VoxelShape modernCollision(BlockState state) {
		return bypass(() -> state.getCollisionShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty()));
	}

	private static @Nullable StateShapes of(BlockState state) {
		if (!ServerVersion.isTranslated() || bypassing == Thread.currentThread()) {
			return null;
		}
		ProtocolVersion version = ServerVersion.current();
		ShapeTable current = table;
		if (current.version() != version) {
			current = rebuild(version);
		}
		return current.shapes().get(state);
	}

	private static synchronized ShapeTable rebuild(ProtocolVersion version) {
		ShapeTable current = table;
		if (current.version() == version) {
			return current;
		}
		ShapeTable built = bypass(() -> {
			ShapeBook book = new ShapeBook(version);
			ConnectionRules.register(book);
			SolidRules.register(book);
			PlantRules.register(book);
			ModernRules.register(book);
			return book.build();
		});
		table = built;
		return built;
	}

	private static <T> T bypass(Supplier<T> action) {
		Thread previous = bypassing;
		bypassing = Thread.currentThread();
		try {
			return action.get();
		} finally {
			bypassing = previous;
		}
	}
}
