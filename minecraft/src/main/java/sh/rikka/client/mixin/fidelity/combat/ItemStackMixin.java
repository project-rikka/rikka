package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyTools;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
	@ModifyReturnValue(method = "getDestroySpeed", at = @At("RETURN"))
	private float rikka$legacyToolSpeed(float speed, BlockState state) {
		return LegacyTools.applies() ? LegacyTools.destroySpeed((ItemStack) (Object) this, state) : speed;
	}

	@ModifyReturnValue(method = "isCorrectToolForDrops", at = @At("RETURN"))
	private boolean rikka$legacyHarvest(boolean correct, BlockState state) {
		return LegacyTools.applies() ? LegacyTools.isCorrectTool((ItemStack) (Object) this, state) : correct;
	}

	@WrapOperation(method = "useOn", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;applyAfterUseComponentSideEffects(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;)Lnet/minecraft/world/item/ItemStack;"))
	private ItemStack rikka$noSideEffectsOnBlocks(ItemStack stack, LivingEntity user, ItemStack before, Operation<ItemStack> original) {
		return ServerVersion.isTranslated() ? stack : original.call(stack, user, before);
	}
}
