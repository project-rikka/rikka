package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.gui.font.GlyphStitcher;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(GlyphStitcher.class)
interface GlyphStitcherAccessor {
	@Accessor("texturePrefix")
	Identifier rikka$texturePrefix();
}
