package sh.rikka.client.mixin.mechanic;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.mechanic.MechanicHooks;

@Mixin(Player.class)
abstract class PlayerMixin {
	@ModifyReturnValue(method = "getFlyingSpeed", at = @At("RETURN"))
	private float rikka$flyBoost(float speed) {
		return MechanicHooks.flyingSpeed((Player) (Object) this, speed);
	}
}
