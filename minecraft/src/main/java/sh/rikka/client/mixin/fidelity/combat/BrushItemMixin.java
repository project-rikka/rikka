package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.item.BrushItem;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BrushItem.class)
abstract class BrushItemMixin {
	@Unique
	private static final double LEGACY_BRUSH_RANGE = 5.0;

	@ModifyExpressionValue(method = "calculateHitResult", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;blockInteractionRange()D"))
	private double rikka$fixedBrushRange(double range) {
		return ServerVersion.atMost(ProtocolVersion.v1_20_2) ? LEGACY_BRUSH_RANGE : range;
	}
}
