package sh.rikka.client.mixin.fidelity.items;

import java.util.function.BooleanSupplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.ArmorHud1_8;
import sh.rikka.client.fidelity.items.EnchantmentAttributes;

@Mixin(ClientLevel.class)
abstract class ClientLevelMixin {
	@Inject(method = "tick", at = @At("HEAD"))
	private void rikka$tickLegacyItems(BooleanSupplier haveTime, CallbackInfo callback) {
		ArmorHud1_8.tick(Minecraft.getInstance().player);
		EnchantmentAttributes.tick((ClientLevel) (Object) this);
	}
}
