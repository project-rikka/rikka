package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.equipment.Equippable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Equippable.class)
abstract class EquippableMixin {
	@Shadow
	@Final
	private EquipmentSlot slot;

	@Inject(method = "swapWithEquipmentSlot", at = @At("HEAD"), cancellable = true)
	private void rikka$noArmorSwap(ItemStack inHand, Player player, CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_3) && !player.getItemBySlot(this.slot).isEmpty()) {
			callback.setReturnValue(InteractionResult.FAIL);
		}
	}

	@WrapOperation(method = "swapWithEquipmentSlot", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isCreative()Z", ordinal = 0))
	private boolean rikka$creativeIgnoresBindingCurse(Player player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20) && original.call(player);
	}

	@WrapOperation(method = "swapWithEquipmentSlot", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isCreative()Z", ordinal = 1))
	private boolean rikka$creativeKeepsHeldStack(Player player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20_3) && original.call(player);
	}
}
