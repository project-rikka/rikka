package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.FlowerPotBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FlowerPotBlock.class)
abstract class FlowerPotBlockMixin {
	@Shadow
	private boolean isEmpty() {
		throw new AssertionError();
	}

	@Inject(method = "useWithoutItem", at = @At("HEAD"), cancellable = true)
	private void rikka$plantStaysPotted(BlockState state, Level level, BlockPos pos, Player player, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (!this.isEmpty() && ServerVersion.atMost(ProtocolVersion.v1_10)) {
			callback.setReturnValue(InteractionResult.CONSUME);
		}
	}
}
