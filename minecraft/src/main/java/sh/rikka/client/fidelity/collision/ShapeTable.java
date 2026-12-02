package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import it.unimi.dsi.fastutil.objects.Reference2ObjectMap;
import it.unimi.dsi.fastutil.objects.Reference2ObjectOpenHashMap;
import java.util.BitSet;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;

record ShapeTable(ProtocolVersion version, Reference2ObjectMap<BlockState, StateShapes> shapes, BitSet fullOutlines, BitSet collidables) {
	static ShapeTable empty(ProtocolVersion version) {
		return new ShapeTable(version, new Reference2ObjectOpenHashMap<>(0), new BitSet(), new BitSet());
	}

	boolean hasFullOutline(BlockState state) {
		return this.fullOutlines.get(Block.BLOCK_STATE_REGISTRY.getId(state));
	}

	boolean hasCollision(BlockState state) {
		return this.collidables.get(Block.BLOCK_STATE_REGISTRY.getId(state));
	}
}
