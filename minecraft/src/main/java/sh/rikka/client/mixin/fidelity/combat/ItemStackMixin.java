package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.tags.ItemTags;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
	@Unique
	private static final float BARE_HAND_SPEED = 1.0F;

	@ModifyReturnValue(method = "getDestroySpeed", at = @At("RETURN"))
	private float rikka$hoesWithoutMiningSpeed(float speed) {
		return ((ItemStack) (Object) this).is(ItemTags.HOES) && ServerVersion.atMost(ProtocolVersion.v1_15_2) ? BARE_HAND_SPEED : speed;
	}

	@WrapOperation(method = "useOn", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;applyAfterUseComponentSideEffects(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;)Lnet/minecraft/world/item/ItemStack;"))
	private ItemStack rikka$noSideEffectsOnBlocks(ItemStack stack, LivingEntity user, ItemStack before, Operation<ItemStack> original) {
		return ServerVersion.isTranslated() ? stack : original.call(stack, user, before);
	}
}
