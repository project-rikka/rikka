package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.gui.font.GlyphStitcher;
import net.minecraft.client.gui.font.glyphs.BakedGlyph;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyEmptyGlyph;
import sh.rikka.client.fidelity.visual.LegacyFontSet;
import sh.rikka.client.fidelity.visual.RenderableGlyphs;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FontSet.class)
abstract class FontSetMixin implements LegacyFontSet {
	@Shadow
	@Final
	private GlyphStitcher stitcher;

	@Shadow
	private BakedGlyph missingGlyph;

	@Unique
	private @Nullable BakedGlyph rikka$emptyGlyph;

	@Unique
	private boolean rikka$defaultFont;

	@Inject(method = "resetTextures", at = @At("TAIL"))
	private void rikka$bakeEmptyGlyph(CallbackInfo callback) {
		this.rikka$emptyGlyph = LegacyEmptyGlyph.INSTANCE.bake(this.stitcher);
		this.rikka$defaultFont = ((GlyphStitcherAccessor) this.stitcher).rikka$texturePrefix().equals(Minecraft.DEFAULT_FONT);
	}

	@Override
	public BakedGlyph rikka$filter(int codePoint, BakedGlyph glyph) {
		if (!ServerVersion.isTranslated()) {
			return glyph;
		}

		BakedGlyph hidden = ServerVersion.atMost(ProtocolVersion.v1_12_2) && this.rikka$emptyGlyph != null ? this.rikka$emptyGlyph : this.missingGlyph;
		if (this.rikka$defaultFont && !RenderableGlyphs.isRenderable(codePoint)) {
			return hidden;
		}

		if (glyph == this.missingGlyph && ServerVersion.atMost(ProtocolVersion.v1_12_2) && this.rikka$emptyGlyph != null) {
			return this.rikka$emptyGlyph;
		}

		return glyph;
	}
}
