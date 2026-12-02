package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.util.Mth;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Mth.class)
abstract class MthMixin {
	@Unique
	private static final float LEGACY_SIN_SCALE = 10430.378F;
	@Unique
	private static final float LEGACY_COS_OFFSET = 16384.0F;
	@Unique
	private static final int LEGACY_SIN_MASK = 65535;

	@Shadow
	@Final
	private static float[] SIN;

	@ModifyReturnValue(method = "sin", at = @At("RETURN"))
	private static float rikka$legacySin(float sine, @Local(argsOnly = true) double angle) {
		if (rikka$usesFloatTable()) {
			return SIN[(int) ((float) angle * LEGACY_SIN_SCALE) & LEGACY_SIN_MASK];
		}
		return sine;
	}

	@ModifyReturnValue(method = "cos", at = @At("RETURN"))
	private static float rikka$legacyCos(float cosine, @Local(argsOnly = true) double angle) {
		if (rikka$usesFloatTable()) {
			return SIN[(int) ((float) angle * LEGACY_SIN_SCALE + LEGACY_COS_OFFSET) & LEGACY_SIN_MASK];
		}
		return cosine;
	}

	@Unique
	private static boolean rikka$usesFloatTable() {
		return ServerVersion.isTranslated() && ServerVersion.atMost(ProtocolVersion.v1_21_9);
	}
}
