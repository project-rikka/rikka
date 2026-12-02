package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.client.gui.Font$PreparedTextBuilder")
abstract class FontPreparedTextBuilderMixin {
	private static final String ACCEPT = "accept(ILnet/minecraft/network/chat/Style;Lnet/minecraft/client/gui/font/glyphs/BakedGlyph;)Z";
	private static final String CREATE_EFFECT = "Lnet/minecraft/client/gui/font/glyphs/EffectGlyph;createEffect(FFFFFIIF)Lnet/minecraft/client/gui/font/TextRenderable;";
	private static final float STRIKETHROUGH_RAISE = 0.5F;

	@ModifyArg(method = ACCEPT, at = @At(value = "INVOKE", target = CREATE_EFFECT, ordinal = 0), index = 1)
	private float rikka$strikethroughTop(float top) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? top - STRIKETHROUGH_RAISE : top;
	}

	@ModifyArg(method = ACCEPT, at = @At(value = "INVOKE", target = CREATE_EFFECT, ordinal = 0), index = 3)
	private float rikka$strikethroughBottom(float bottom) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? bottom - STRIKETHROUGH_RAISE : bottom;
	}
}
