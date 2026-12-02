package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.client.gui.screens.inventory.BookSignScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.BookLimits;

@Mixin(BookSignScreen.class)
abstract class BookSignScreenMixin {
	@ModifyExpressionValue(method = "init", at = @At(value = "CONSTANT", args = "intValue=15"))
	private int rikka$titleLength(int length) {
		return BookLimits.titleLength(length);
	}
}
