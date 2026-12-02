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
	private static final double SLEEPING_BED_OFFSET = 0.4;
	private static final double SLEEPING_LOWERING = 0.3F;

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
		if (state.pose != Pose.SLEEPING || bed == null) {
			return offset;
		}

		Vec3 result = offset;
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			result = result.subtract(bed.getStepX() * SLEEPING_BED_OFFSET, 0.0, bed.getStepZ() * SLEEPING_BED_OFFSET);
		}

		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			result = result.subtract(0.0, SLEEPING_LOWERING, 0.0);
		}

		return result;
	}
}
