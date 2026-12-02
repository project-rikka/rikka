package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.phys.Vec3;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AvatarRenderer.class)
abstract class AvatarRendererMixin {
	private static final String RENDER_OFFSET = "getRenderOffset(Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;)Lnet/minecraft/world/phys/Vec3;";
	private static final float LEGACY_SLEEP_OFFSET = 1.8F;
	private static final float MODERN_SLEEP_OFFSET_MARGIN = 0.1F;
	private static final double LEGACY_SLEEP_Y_OFFSET = 0.2;

	@ModifyExpressionValue(
		method = RENDER_OFFSET,
		at = @At(value = "FIELD", target = "Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;isCrouching:Z", opcode = Opcodes.GETFIELD)
	)
	private boolean rikka$crouchOffset(boolean crouching) {
		return crouching && ServerVersion.newerThan(ProtocolVersion.v1_11_1);
	}

	@ModifyReturnValue(method = RENDER_OFFSET, at = @At("RETURN"))
	private Vec3 rikka$sleepingOffset(Vec3 offset, @Local(argsOnly = true) AvatarRenderState state) {
		Direction bed = state.bedOrientation;
		if (state.pose != Pose.SLEEPING || bed == null || !ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return offset;
		}

		double headward = LEGACY_SLEEP_OFFSET - (state.eyeHeight - MODERN_SLEEP_OFFSET_MARGIN);
		double lowering = ServerVersion.atMost(ProtocolVersion.v1_7_6) ? LEGACY_SLEEP_Y_OFFSET : 0.0;
		return offset.subtract(bed.getStepX() * headward, lowering, bed.getStepZ() * headward);
	}
}
