package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.components.MultiLineEditBox;
import net.minecraft.client.gui.screens.inventory.BookEditScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.BookLimits;

@Mixin(BookEditScreen.class)
abstract class BookEditScreenMixin {
	@ModifyExpressionValue(method = "init", at = @At(value = "CONSTANT", args = "intValue=1024"))
	private int rikka$pageLength(int length) {
		return BookLimits.pageLength(length);
	}

	@WrapOperation(method = "init", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/MultiLineEditBox;setLineLimit(I)V"))
	private void rikka$pageLines(MultiLineEditBox box, int lines, Operation<Void> original) {
		original.call(box, BookLimits.pageLines(lines));
	}

	@ModifyExpressionValue(method = "appendPageToBook", at = @At(value = "CONSTANT", args = "intValue=100"))
	private int rikka$pageCount(int count) {
		return BookLimits.pageCount(count);
	}
}
