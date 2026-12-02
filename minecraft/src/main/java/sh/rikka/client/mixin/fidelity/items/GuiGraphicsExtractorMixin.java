package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.ViaItemTags;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(GuiGraphicsExtractor.class)
abstract class GuiGraphicsExtractorMixin {
	@ModifyExpressionValue(method = "itemCount", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;getCount()I"))
	private int rikka$legacyCount(int count, @Local(argsOnly = true) ItemStack stack) {
		return ServerVersion.atMost(ProtocolVersion.v1_10) ? ViaItemTags.legacyCount(stack) : count;
	}

	@WrapOperation(method = "itemCount", at = @At(value = "INVOKE", target = "Ljava/lang/String;valueOf(I)Ljava/lang/String;", remap = false))
	private String rikka$redNonPositiveCount(int count, Operation<String> original) {
		String text = original.call(count);
		return ServerVersion.atMost(ProtocolVersion.v1_10) && count <= 0 ? ChatFormatting.RED + text : text;
	}
}
