package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.level.block.ShelfBlock;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ShelfBlock.class)
abstract class ShelfBlockMixin {
	@ModifyExpressionValue(method = "useItemOn", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;isEmpty()Z", ordinal = 0))
	private boolean rikka$emptyHandStillUses(boolean empty) {
		return empty && ServerVersion.atLeast(ProtocolVersion.v1_21_11);
	}

	@ModifyExpressionValue(method = "useItemOn", at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;CONSUME:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC, ordinal = 0))
	private InteractionResult.Success rikka$swingOnShelf(InteractionResult.Success result) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? InteractionResult.SUCCESS : result;
	}
}
