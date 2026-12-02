package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.BitSet;
import java.util.function.Supplier;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyShapes {
	private static volatile ShapeTable table = ShapeTable.empty(ProtocolTranslator.NATIVE);
	private static final ScopedValue<Boolean> BYPASSING = ScopedValue.newInstance();

	private LegacyShapes() {
	}

	public static @Nullable VoxelShape outline(BlockState state, BlockGetter level, BlockPos pos, CollisionContext context) {
		StateShapes shapes = of(state);
		if (shapes == null) {
			return null;
		}
		ShapeAt dynamic = shapes.outlineAt();
		return dynamic != null ? dynamic.at(level, pos, context) : shapes.outline();
	}

	public static @Nullable VoxelShape collision(BlockState state, BlockGetter level, BlockPos pos, CollisionContext context) {
		StateShapes shapes = of(state);
		if (shapes == null) {
			return null;
		}
		ShapeAt dynamic = shapes.collisionAt();
		return dynamic != null ? dynamic.at(level, pos, context) : shapes.collision();
	}

	public static @Nullable VoxelShape collision(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.collision();
	}

	public static @Nullable VoxelShape selection(BlockState state) {
		StateShapes shapes = of(state);
		return shapes == null ? null : shapes.selection();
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

	static boolean hasCollision(BlockState state) {
		return ModernShapes.COLLIDABLES.get(Block.BLOCK_STATE_REGISTRY.getId(state));
	}

	static boolean hasFullOutline(BlockState state) {
		return ModernShapes.FULL_OUTLINES.get(Block.BLOCK_STATE_REGISTRY.getId(state));
	}

	static VoxelShape modernOutline(BlockState state) {
		return bypass(() -> state.getShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty()));
	}

	static VoxelShape modernCollision(BlockState state) {
		return bypass(() -> state.getCollisionShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty()));
	}

	private static @Nullable StateShapes of(BlockState state) {
		if (!ServerVersion.isTranslated() || BYPASSING.isBound()) {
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
			ContextRules.register(book);
			SelectionRules.register(book);
			return book.build();
		});
		table = built;
		return built;
	}

	private static <T> T bypass(Supplier<T> action) {
		return ScopedValue.where(BYPASSING, Boolean.TRUE).call(action::get);
	}

	private static final class ModernShapes {
		private static final BitSet FULL_OUTLINES = new BitSet();
		private static final BitSet COLLIDABLES = new BitSet();

		static {
			for (Block block : BuiltInRegistries.BLOCK) {
				for (BlockState state : block.getStateDefinition().getPossibleStates()) {
					int id = Block.BLOCK_STATE_REGISTRY.getId(state);
					if (Block.isShapeFullBlock(modernOutline(state))) {
						FULL_OUTLINES.set(id);
					}
					if (!modernCollision(state).isEmpty()) {
						COLLIDABLES.set(id);
					}
				}
			}
		}

		private ModernShapes() {
		}
	}
}
