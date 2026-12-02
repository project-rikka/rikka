package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import it.unimi.dsi.fastutil.objects.Reference2ObjectOpenHashMap;
import java.util.BitSet;
import java.util.function.Function;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;

final class ShapeBook {
	private final ProtocolVersion version;
	private final Reference2ObjectOpenHashMap<BlockState, StateShapes> shapes = new Reference2ObjectOpenHashMap<>();

	ShapeBook(ProtocolVersion version) {
		this.version = version;
	}

	ProtocolVersion version() {
		return this.version;
	}

	boolean atMost(ProtocolVersion limit) {
		return this.version.olderThanOrEqualTo(limit);
	}

	boolean newerThan(ProtocolVersion limit) {
		return this.version.newerThan(limit);
	}

	boolean between(ProtocolVersion oldest, ProtocolVersion newest) {
		return this.version.betweenInclusive(oldest, newest);
	}

	void add(Class<? extends Block> type, Function<BlockState, StateShapes> rule) {
		for (Block block : BuiltInRegistries.BLOCK) {
			if (type.isInstance(block)) {
				this.add(block, rule);
			}
		}
	}

	void add(Block block, Function<BlockState, StateShapes> rule) {
		for (BlockState state : block.getStateDefinition().getPossibleStates()) {
			StateShapes result = rule.apply(state);
			if (result != null) {
				this.shapes.merge(state, result, StateShapes::merge);
			}
		}
	}

	ShapeTable build(BitSet fullOutlines, BitSet collidables) {
		return new ShapeTable(this.version, this.shapes, fullOutlines, collidables);
	}
}
