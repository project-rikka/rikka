package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyEntityDimensions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EntityType.class)
abstract class EntityTypeMixin {
	@ModifyReturnValue(method = "getDimensions", at = @At("RETURN"))
	private EntityDimensions rikka$legacyDimensions(EntityDimensions dimensions) {
		return ServerVersion.isTranslated() ? LegacyEntityDimensions.of(this.rikka$self(), dimensions) : dimensions;
	}

	@ModifyReturnValue(method = "getWidth", at = @At("RETURN"))
	private float rikka$legacyWidth(float width) {
		return ServerVersion.isTranslated() ? this.rikka$self().getDimensions().width() : width;
	}

	@ModifyReturnValue(method = "getHeight", at = @At("RETURN"))
	private float rikka$legacyHeight(float height) {
		return ServerVersion.isTranslated() ? this.rikka$self().getDimensions().height() : height;
	}

	@Unique
	private EntityType<?> rikka$self() {
		return (EntityType<?>) (Object) this;
	}
}
