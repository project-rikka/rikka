package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.KnowledgeBookItem;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(KnowledgeBookItem.class)
abstract class KnowledgeBookItemMixin {
	@WrapOperation(method = "use", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;consume(ILnet/minecraft/world/entity/LivingEntity;)V"))
	private void rikka$consumeWholeStack(ItemStack stack, int amount, LivingEntity owner, Operation<Void> original, Level level, Player player, InteractionHand hand) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			original.call(stack, amount, owner);
		} else if (!owner.hasInfiniteMaterials()) {
			owner.setItemInHand(hand, ItemStack.EMPTY);
		}
	}
}
