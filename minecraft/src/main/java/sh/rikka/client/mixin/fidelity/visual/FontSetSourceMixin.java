package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.gui.font.glyphs.BakedGlyph;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyFontSet;

@Mixin(FontSet.Source.class)
abstract class FontSetSourceMixin {
	@Shadow
	@Final
	FontSet this$0;

	@ModifyReturnValue(method = "getGlyph", at = @At("RETURN"))
	private BakedGlyph rikka$filterGlyph(BakedGlyph glyph, @Local(argsOnly = true) int codePoint) {
		return ((LegacyFontSet) this.this$0).rikka$filter(codePoint, glyph);
	}
}
