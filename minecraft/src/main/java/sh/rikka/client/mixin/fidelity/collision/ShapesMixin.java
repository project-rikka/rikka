package sh.rikka.client.mixin.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.Direction;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.collision.LegacyCollide;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Shapes.class)
abstract class ShapesMixin {
	@Inject(method = "collide", at = @At("HEAD"), cancellable = true)
	private static void rikka$legacyCollide(Direction.Axis axis, AABB moving, Iterable<VoxelShape> shapes, double distance, CallbackInfoReturnable<Double> cir) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			cir.setReturnValue(LegacyCollide.collide(axis, moving, shapes, distance));
		}
	}
}
