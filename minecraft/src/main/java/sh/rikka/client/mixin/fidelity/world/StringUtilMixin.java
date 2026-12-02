package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.util.StringUtil;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.ChatLength;

@Mixin(StringUtil.class)
abstract class StringUtilMixin {
	@ModifyExpressionValue(method = "trimChatMessage", at = @At(value = "CONSTANT", args = "intValue=256"))
	private static int rikka$chatLength(int limit) {
		return ChatLength.limit();
	}
}
