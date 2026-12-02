package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.network.CompressionDecoder;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(CompressionDecoder.class)
abstract class CompressionDecoderMixin {
	private static final int LEGACY_MAXIMUM_UNCOMPRESSED = 2097152;

	@Shadow
	private boolean validateDecompressed;

	@ModifyExpressionValue(method = "decode", at = @At(value = "CONSTANT", args = "intValue=8388608"))
	private int rikka$legacyMaximum(int maximum) {
		return this.validateDecompressed ? LEGACY_MAXIMUM_UNCOMPRESSED : maximum;
	}
}
