package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.ContainerActions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractContainerMenu.class)
abstract class AbstractContainerMenuMixin implements ContainerActions {
	@Shadow
	private ItemStack carried;

	private short rikka$actionId;

	@ModifyVariable(method = "initializeContents", at = @At("HEAD"), argsOnly = true)
	private ItemStack rikka$keepCursor(ItemStack incoming) {
		return ServerVersion.olderThan(ProtocolVersion.v1_17_1) ? this.carried : incoming;
	}

	@Override
	public short rikka$nextActionId() {
		return ++this.rikka$actionId;
	}
}
