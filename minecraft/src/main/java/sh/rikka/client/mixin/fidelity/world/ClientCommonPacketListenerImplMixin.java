package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.net.URL;
import java.time.Duration;
import java.util.function.BooleanSupplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.common.ClientboundPingPacket;
import net.minecraft.network.protocol.common.ClientboundResourcePackPushPacket;
import net.minecraft.network.ServerboundPacketListener;
import net.minecraft.network.protocol.common.ServerboundResourcePackPacket;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientCommonPacketListenerImpl.class)
abstract class ClientCommonPacketListenerImplMixin {
	private static final int CONTAINER_ID_SHIFT = 16;
	private static final int CONTAINER_ID_MASK = 0xFF;
	private static final int INVENTORY_CONTAINER_ID = 0;

	@Shadow
	@Final
	protected Minecraft minecraft;

	@Shadow
	@Final
	protected Connection connection;

	@Shadow
	private static @Nullable URL parseResourcePackUrl(String url) {
		throw new AssertionError();
	}

	@WrapOperation(
		method = "handleKeepAlive",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/multiplayer/ClientCommonPacketListenerImpl;sendWhen(Lnet/minecraft/network/protocol/Packet;Ljava/util/function/BooleanSupplier;Ljava/time/Duration;)V"
		)
	)
	private void rikka$answerKeepAliveAtOnce(
		ClientCommonPacketListenerImpl listener,
		Packet<? extends ServerboundPacketListener> packet,
		BooleanSupplier condition,
		Duration expiry,
		Operation<Void> original
	) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_3)) {
			listener.send(packet);
		} else {
			original.call(listener, packet, condition, expiry);
		}
	}

	@WrapWithCondition(
		method = "handlePing",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientCommonPacketListenerImpl;send(Lnet/minecraft/network/protocol/Packet;)V")
	)
	private boolean rikka$ignoreForeignContainerAck(ClientCommonPacketListenerImpl listener, Packet<?> pong, @Local(argsOnly = true) ClientboundPingPacket ping) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_16_4) || this.minecraft.player == null) {
			return true;
		}
		int containerId = (ping.getId() >> CONTAINER_ID_SHIFT) & CONTAINER_ID_MASK;
		return containerId == INVENTORY_CONTAINER_ID || containerId == this.minecraft.player.containerMenu.containerId;
	}

	@Inject(method = "handleResourcePackPush", at = @At("HEAD"), cancellable = true)
	private void rikka$validatePackUrlOnNetworkThread(ClientboundResourcePackPushPacket packet, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20_2) && parseResourcePackUrl(packet.url()) == null) {
			this.connection.send(new ServerboundResourcePackPacket(packet.id(), ServerboundResourcePackPacket.Action.INVALID_URL));
			callback.cancel();
		}
	}
}
