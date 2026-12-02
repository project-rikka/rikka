package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LivingEntity.class)
abstract class LivingEntityMixin {
	@ModifyReturnValue(method = "getEquipmentSlotForItem", at = @At("RETURN"))
	private EquipmentSlot rikka$shieldStaysInHand(EquipmentSlot slot, ItemStack stack) {
		return ServerVersion.atMost(ProtocolVersion.v1_9_3) && stack.is(Items.SHIELD) ? EquipmentSlot.MAINHAND : slot;
	}
}
