package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import java.util.Set;
import net.minecraft.client.Options;
import net.minecraft.client.gui.font.FontManager;
import net.minecraft.client.gui.font.FontOption;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyUnicodeFont;

@Mixin(FontManager.class)
abstract class FontManagerMixin {
	@ModifyReturnValue(method = "getFontOptions", at = @At("RETURN"))
	private static Set<FontOption> rikka$unicodeLanguage(Set<FontOption> options, Options settings) {
		if (LegacyUnicodeFont.active()) {
			options.add(FontOption.UNIFORM);
		}

		return options;
	}
}
