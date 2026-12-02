package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.inventory.AbstractRecipeBookScreen;
import net.minecraft.world.inventory.RecipeBookMenu;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.LegacyRecipeBooks;

@Mixin(AbstractRecipeBookScreen.class)
abstract class AbstractRecipeBookScreenMixin {
	@WrapOperation(method = "initButton", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/screens/inventory/AbstractRecipeBookScreen;addRenderableWidget(Lnet/minecraft/client/gui/components/events/GuiEventListener;)Lnet/minecraft/client/gui/components/events/GuiEventListener;"))
	private GuiEventListener rikka$noRecipeBookButton(AbstractRecipeBookScreen<?> screen, GuiEventListener button, Operation<GuiEventListener> original) {
		RecipeBookMenu menu = screen.getMenu();
		return LegacyRecipeBooks.exists(menu.getRecipeBookType()) ? original.call(screen, button) : button;
	}
}
