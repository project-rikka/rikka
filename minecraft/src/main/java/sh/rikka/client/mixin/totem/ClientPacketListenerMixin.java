package sh.rikka.client.mixin.totem;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.counter.TotemHooks;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
	@Inject(
		method = "handleEntityEvent",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/network/protocol/game/ClientboundEntityEventPacket;getEntity(Lnet/minecraft/world/level/Level;)Lnet/minecraft/world/entity/Entity;"
		)
	)
	private void rikka$totemUsed(ClientboundEntityEventPacket packet, CallbackInfo callback) {
		TotemHooks.entityEvent(packet);
	}
}
