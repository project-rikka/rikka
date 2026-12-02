package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.BlockPosition;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.provider.PlayerLookTargetProvider;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import org.jspecify.annotations.Nullable;

final class LookTargetProvider extends PlayerLookTargetProvider {
	@Override
	public @Nullable BlockPosition getPlayerLookTarget(UserConnection connection) {
		if (Minecraft.getInstance().hitResult instanceof BlockHitResult hit && hit.getType() == HitResult.Type.BLOCK) {
			BlockPos position = hit.getBlockPos();
			return new BlockPosition(position.getX(), position.getY(), position.getZ());
		}
		return null;
	}
}
