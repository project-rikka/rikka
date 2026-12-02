package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.ClientSuggestionProvider;
import net.minecraft.network.protocol.Packet;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.TabCompletion;

@Mixin(ClientSuggestionProvider.class)
abstract class ClientSuggestionProviderMixin {
	@WrapWithCondition(
		method = "customSuggestion",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V")
	)
	private boolean rikka$requestOnlyOnTab(ClientPacketListener listener, Packet<?> request) {
		if (!TabCompletion.onlyOnTab()) {
			return true;
		}
		TabCompletion.hold(() -> listener.send(request));
		return false;
	}
}
