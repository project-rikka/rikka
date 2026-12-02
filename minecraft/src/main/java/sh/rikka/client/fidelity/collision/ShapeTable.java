package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import it.unimi.dsi.fastutil.objects.Reference2ObjectMap;
import it.unimi.dsi.fastutil.objects.Reference2ObjectOpenHashMap;
import net.minecraft.world.level.block.state.BlockState;

record ShapeTable(ProtocolVersion version, Reference2ObjectMap<BlockState, StateShapes> shapes) {
	static ShapeTable empty(ProtocolVersion version) {
		return new ShapeTable(version, new Reference2ObjectOpenHashMap<>(0));
	}
}
