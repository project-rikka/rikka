package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.screens.inventory.AbstractSignEditScreen;
import net.minecraft.world.level.block.entity.SignBlockEntity;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractSignEditScreen.class)
abstract class AbstractSignEditScreenMixin {
	@Shadow
	@Final
	protected SignBlockEntity sign;

	@Inject(method = "isValid", at = @At("HEAD"), cancellable = true)
	private void rikka$keepDistantSignOpen(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_4)) {
			callback.setReturnValue(this.sign.getType().isValid(this.sign.getBlockState()));
		}
	}
}
