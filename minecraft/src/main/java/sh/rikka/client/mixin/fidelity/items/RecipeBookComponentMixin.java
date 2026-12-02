package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.world.inventory.RecipeBookMenu;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.LegacyRecipeBooks;

@Mixin(RecipeBookComponent.class)
abstract class RecipeBookComponentMixin<T extends RecipeBookMenu> {
	@Shadow
	@Final
	protected T menu;

	@ModifyReturnValue(method = "isVisibleAccordingToBookData", at = @At("RETURN"))
	private boolean rikka$hideMissingBook(boolean visible) {
		return visible && LegacyRecipeBooks.exists(this.menu.getRecipeBookType());
	}
}
