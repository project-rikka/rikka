package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.core.NonNullList;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import sh.rikka.client.fidelity.items.ContainerActions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractContainerMenu.class)
abstract class AbstractContainerMenuMixin implements ContainerActions {
	@Shadow
	private ItemStack carried;

	@Shadow
	@Final
	public NonNullList<Slot> slots;

	private short rikka$actionId;

	private ItemStack rikka$quickMoveClaim = ItemStack.EMPTY;

	@ModifyVariable(method = "initializeContents", at = @At("HEAD"), argsOnly = true)
	private List<ItemStack> rikka$dropSurplusContents(List<ItemStack> items) {
		return ServerVersion.isTranslated() && items.size() > this.slots.size() ? items.subList(0, this.slots.size()) : items;
	}

	@ModifyVariable(method = "initializeContents", at = @At("HEAD"), argsOnly = true)
	private ItemStack rikka$keepCursor(ItemStack incoming) {
		return ServerVersion.olderThan(ProtocolVersion.v1_17_1) ? this.carried : incoming;
	}

	@WrapOperation(method = "doClick", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/inventory/AbstractContainerMenu;quickMoveStack(Lnet/minecraft/world/entity/player/Player;I)Lnet/minecraft/world/item/ItemStack;"))
	private ItemStack rikka$recordQuickMove(AbstractContainerMenu menu, Player player, int slotIndex, Operation<ItemStack> original) {
		ItemStack moved = original.call(menu, player, slotIndex);
		if (!moved.isEmpty() && ItemStack.isSameItem(this.slots.get(slotIndex).getItem(), moved)) {
			this.rikka$quickMoveClaim = moved.copy();
		}
		return moved;
	}

	@Override
	public short rikka$nextActionId() {
		return ++this.rikka$actionId;
	}

	@Override
	public void rikka$beginQuickMove() {
		this.rikka$quickMoveClaim = ItemStack.EMPTY;
	}

	@Override
	public ItemStack rikka$quickMoveClaim() {
		return this.rikka$quickMoveClaim;
	}
}
