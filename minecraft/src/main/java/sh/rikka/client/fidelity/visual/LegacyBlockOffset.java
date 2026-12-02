package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyBlockOffset {
	private LegacyBlockOffset() {
	}

	public static boolean hasShapeOffset() {
		return ServerVersion.newerThan(ProtocolVersion.v1_12_2);
	}

	public static boolean replacesRenderOffset() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2);
	}

	public static Vec3 render(BlockState state, BlockPos pos) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return Vec3.ZERO;
		}
		return ((RenderOffset) state).rikka$renderOffset(pos);
	}

	public interface RenderOffset {
		Vec3 rikka$renderOffset(BlockPos pos);
	}
}
