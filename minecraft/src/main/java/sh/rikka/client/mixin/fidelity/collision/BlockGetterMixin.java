package sh.rikka.client.mixin.fidelity.collision;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.BlockGetter;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyCollide;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockGetter.class)
interface BlockGetterMixin {
	@ModifyExpressionValue(method = "forEachBlockIntersectedBetween", at = @At(value = "CONSTANT", args = "floatValue=1.0E-5"))
	private static float rikka$legacyIntersectionEpsilon(float epsilon) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_7) ? LegacyCollide.INTERSECTION_EPSILON : epsilon;
	}
}
