package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.renderer.extract.LevelExtractor;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LevelExtractor.class)
abstract class LevelExtractorMixin {
	private static final Double UNSCALED_ENTITY_DISTANCE = 1.0;

	@ModifyExpressionValue(
		method = "extractVisibleEntities",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 0)
	)
	private Object rikka$entityDistanceScaling(Object scaling) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? UNSCALED_ENTITY_DISTANCE : scaling;
	}
}
