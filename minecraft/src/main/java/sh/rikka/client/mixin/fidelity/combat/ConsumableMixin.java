package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.component.Consumable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Consumable.class)
abstract class ConsumableMixin {
	@WrapOperation(method = "startConsuming", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/InteractionResult$Success;heldItemTransformedTo(Lnet/minecraft/world/item/ItemStack;)Lnet/minecraft/world/InteractionResult$Success;"))
	private InteractionResult.Success rikka$keepMilkBucket(InteractionResult.Success success, ItemStack result, Operation<InteractionResult.Success> original, LivingEntity user, ItemStack stack, InteractionHand hand) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20_5) && stack.is(Items.MILK_BUCKET)) {
			return original.call(success, stack.isEmpty() ? new ItemStack(Items.BUCKET) : stack);
		}
		return original.call(success, result);
	}
}
