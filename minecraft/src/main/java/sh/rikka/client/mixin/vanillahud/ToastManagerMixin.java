package sh.rikka.client.mixin.vanillahud;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.toasts.ToastManager;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.mods.vanillahud.VanillaHudHooks;

@Mixin(ToastManager.class)
abstract class ToastManagerMixin {
	@WrapMethod(method = "extractRenderState")
	private void rikka$place(GuiGraphicsExtractor graphics, Operation<Void> original) {
		VanillaHudHooks.toasts((ToastManager) (Object) this, graphics, () -> original.call(graphics));
	}
}
