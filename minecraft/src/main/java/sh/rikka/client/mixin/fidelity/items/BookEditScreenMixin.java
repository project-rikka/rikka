package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.components.MultiLineEditBox;
import net.minecraft.client.gui.screens.inventory.BookEditScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;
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

	@ModifyArg(method = "init", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/MultiLineEditBox$Builder;setX(I)Lnet/minecraft/client/gui/components/MultiLineEditBox$Builder;"), index = 0)
	private int rikka$boxLeft(int left) {
		return BookLimits.boxLeft(left);
	}

	@ModifyArg(method = "init", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/MultiLineEditBox$Builder;build(Lnet/minecraft/client/gui/Font;IILnet/minecraft/network/chat/Component;)Lnet/minecraft/client/gui/components/MultiLineEditBox;"), index = 1)
	private int rikka$boxWidth(int width) {
		return BookLimits.boxWidth(width);
	}

	@ModifyExpressionValue(method = "appendPageToBook", at = @At(value = "CONSTANT", args = "intValue=100"))
	private int rikka$pageCount(int count) {
		return BookLimits.pageCount(count);
	}
}
