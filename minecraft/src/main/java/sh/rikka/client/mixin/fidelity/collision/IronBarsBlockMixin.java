package sh.rikka.client.mixin.fidelity.collision;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Share;
import com.llamalad7.mixinextras.sugar.ref.LocalIntRef;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.CrossCollisionBlock;
import net.minecraft.world.level.block.IronBarsBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyConnections;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(IronBarsBlock.class)
abstract class IronBarsBlockMixin {
	@ModifyReturnValue(method = "attachsTo", at = @At("RETURN"))
	private boolean rikka$legacyAttachment(boolean attaches, BlockState state, boolean faceSolid) {
		if (!ServerVersion.isTranslated()) {
			return attaches;
		}
		return LegacyConnections.pane(ServerVersion.current(), state, faceSolid, attaches);
	}

	@WrapOperation(
		method = "getStateForPlacement",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/block/IronBarsBlock;attachsTo(Lnet/minecraft/world/level/block/state/BlockState;Z)Z")
	)
	private boolean rikka$countAttachments(IronBarsBlock block, BlockState state, boolean faceSolid, Operation<Boolean> original, @Share("attachments") LocalIntRef attachments) {
		boolean attaches = original.call(block, state, faceSolid);
		if (attaches) {
			attachments.set(attachments.get() + 1);
		}
		return attaches;
	}

	@ModifyReturnValue(method = "getStateForPlacement", at = @At("RETURN"))
	private @Nullable BlockState rikka$legacyIsolatedPlacement(@Nullable BlockState state, @Share("attachments") LocalIntRef attachments) {
		if (state == null || attachments.get() != 0 || !ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return state;
		}
		return state
			.setValue(CrossCollisionBlock.NORTH, true)
			.setValue(CrossCollisionBlock.SOUTH, true)
			.setValue(CrossCollisionBlock.WEST, true)
			.setValue(CrossCollisionBlock.EAST, true);
	}
}
