package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.libs.mcstructs.text.TextComponent;
import com.viaversion.viaversion.libs.mcstructs.text.stringformat.StringFormat;
import com.viaversion.viaversion.libs.mcstructs.text.stringformat.handling.ColorHandling;
import com.viaversion.viaversion.libs.mcstructs.text.stringformat.handling.DeserializerUnknownHandling;
import com.viaversion.viaversion.util.ComponentUtil;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(ComponentUtil.class)
abstract class ComponentUtilMixin {
	@WrapOperation(
		method = {"legacyToJson", "legacyToJsonString(Ljava/lang/String;Z)Ljava/lang/String;"},
		at = @At(
			value = "INVOKE",
			target = "Lcom/viaversion/viaversion/libs/mcstructs/text/stringformat/StringFormat;fromString(Ljava/lang/String;Lcom/viaversion/viaversion/libs/mcstructs/text/stringformat/handling/ColorHandling;Lcom/viaversion/viaversion/libs/mcstructs/text/stringformat/handling/DeserializerUnknownHandling;)Lcom/viaversion/viaversion/libs/mcstructs/text/TextComponent;"
		)
	)
	private static TextComponent rikka$keepEmptySections(
		StringFormat format,
		String text,
		ColorHandling colors,
		DeserializerUnknownHandling unknown,
		Operation<TextComponent> original
	) {
		return format.fromString(text, colors, unknown, false);
	}
}
