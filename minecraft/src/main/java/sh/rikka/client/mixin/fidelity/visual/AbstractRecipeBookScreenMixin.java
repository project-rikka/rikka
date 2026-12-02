package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractFurnaceScreen;
import net.minecraft.client.gui.screens.inventory.AbstractRecipeBookScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractRecipeBookScreen.class)
abstract class AbstractRecipeBookScreenMixin {
	@WrapOperation(
		method = "initButton",
		at = @At(
			value = "INVOKE",
			target = "addRenderableWidget(Lnet/minecraft/client/gui/components/events/GuiEventListener;)Lnet/minecraft/client/gui/components/events/GuiEventListener;"
		)
	)
	private GuiEventListener rikka$withoutRecipeBook(Screen screen, GuiEventListener button, Operation<GuiEventListener> original) {
		ProtocolVersion lastWithout = screen instanceof AbstractFurnaceScreen<?> ? ProtocolVersion.v1_12_2 : ProtocolVersion.v1_11_1;
		return ServerVersion.atMost(lastWithout) ? button : original.call(screen, button);
	}
}
