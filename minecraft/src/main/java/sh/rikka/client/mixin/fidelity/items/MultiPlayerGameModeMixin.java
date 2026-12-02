package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.ContainerInput;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.LegacyContainerClicks;
import sh.rikka.client.fidelity.items.PickBlock;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MultiPlayerGameMode.class)
abstract class MultiPlayerGameModeMixin {
	@Inject(method = "handleContainerInput", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyContainerClick(int containerId, int slotNum, int buttonNum, ContainerInput input, Player player, CallbackInfo callback) {
		if (LegacyContainerClicks.applies()) {
			LegacyContainerClicks.click(containerId, slotNum, buttonNum, input, player);
			callback.cancel();
		}
	}

	@Inject(method = "handlePickItemFromBlock", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPickBlock(BlockPos pos, boolean includeData, CallbackInfo callback) {
		if (PickBlock.applies()) {
			PickBlock.block(pos, includeData);
			callback.cancel();
		}
	}

	@Inject(method = "handlePickItemFromEntity", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPickEntity(Entity entity, boolean includeData, CallbackInfo callback) {
		if (PickBlock.applies()) {
			PickBlock.entity(entity);
			callback.cancel();
		}
	}

	@WrapOperation(method = "dropItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Inventory;removeFromSelected(Z)Lnet/minecraft/world/item/ItemStack;"))
	private ItemStack rikka$serverRemovesDroppedItem(Inventory inventory, boolean all, Operation<ItemStack> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13) ? ItemStack.EMPTY : original.call(inventory, all);
	}

	@WrapOperation(method = "dropItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z"))
	private boolean rikka$noDropSwing(LocalPlayer player, InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, Operation<Boolean> original) {
		return !ServerVersion.atMost(ProtocolVersion.v1_14_4) && original.call(player, hand, animation, sendToSwingingEntity);
	}
}
