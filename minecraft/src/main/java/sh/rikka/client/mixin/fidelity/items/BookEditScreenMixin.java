package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.screens.inventory.BookEditScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.BookLimits;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BookEditScreen.class)
abstract class BookEditScreenMixin {
	@ModifyExpressionValue(method = "init", at = @At(value = "CONSTANT", args = "intValue=1024"))
	private int rikka$pageLength(int length) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? BookLimits.LEGACY_PAGE_LENGTH : length;
	}

	@ModifyExpressionValue(method = "appendPageToBook", at = @At(value = "CONSTANT", args = "intValue=100"))
	private int rikka$pageCount(int count) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? BookLimits.LEGACY_PAGE_COUNT : count;
	}
}
