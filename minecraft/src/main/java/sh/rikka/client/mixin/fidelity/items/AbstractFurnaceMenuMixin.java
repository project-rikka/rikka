package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.inventory.AbstractFurnaceMenu;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.RecipeType;
import net.minecraft.world.item.crafting.SingleRecipeInput;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.items.LegacyFurnaceFuels;
import sh.rikka.client.fidelity.items.LegacyRecipes;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractFurnaceMenu.class)
abstract class AbstractFurnaceMenuMixin {
	@Shadow
	@Final
	protected Level level;

	@Inject(method = "canSmelt", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySmeltables(ItemStack stack, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_11_1)) {
			callback.setReturnValue(LegacyRecipes.manager(this.level.registryAccess())
				.firstMatch(RecipeType.SMELTING, new SingleRecipeInput(stack), this.level).isPresent());
		}
	}

	@Inject(method = "isFuel", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyFuels(ItemStack stack, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.olderThan(ProtocolVersion.v1_14)) {
			callback.setReturnValue(LegacyFurnaceFuels.isFuel(stack));
		}
	}
}
