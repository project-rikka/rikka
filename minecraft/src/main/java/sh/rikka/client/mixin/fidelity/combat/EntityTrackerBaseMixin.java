package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.data.entity.EntityTrackerBase;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(value = EntityTrackerBase.class, remap = false)
abstract class EntityTrackerBaseMixin {
	@ModifyReturnValue(method = "canInstaBuild", at = @At("RETURN"))
	private boolean rikka$clientDecidesCreativeSlots(boolean instaBuild) {
		return true;
	}
}
