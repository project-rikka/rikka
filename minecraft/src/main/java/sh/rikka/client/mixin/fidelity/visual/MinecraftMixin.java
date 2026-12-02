package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyUnicodeFont;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
	@ModifyReturnValue(method = "isEnforceUnicode", at = @At("RETURN"))
	private boolean rikka$unicodeLanguage(boolean enforced) {
		return enforced || LegacyUnicodeFont.active();
	}
}
