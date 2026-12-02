package sh.rikka.client.mixin.protocol;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import io.netty.channel.ChannelConfig;
import io.netty.channel.ChannelHandlerContext;
import net.minecraft.network.ProtocolSwapHandler;
import net.minecraft.network.protocol.Packet;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ProtocolTranslator;

@Mixin(ProtocolSwapHandler.class)
interface ProtocolSwapHandlerMixin {
	@WrapOperation(
		method = "handleInboundTerminalPacket",
		at = @At(value = "INVOKE", target = "Lio/netty/channel/ChannelConfig;setAutoRead(Z)Lio/netty/channel/ChannelConfig;", remap = false)
	)
	private static ChannelConfig rikka$keepReading(
		ChannelConfig config, boolean autoRead, Operation<ChannelConfig> original, ChannelHandlerContext context, Packet<?> packet
	) {
		if (ProtocolTranslator.switchesPhasesOnMainThread(ProtocolTranslator.serverVersion(context.channel()))) {
			return config;
		}
		return original.call(config, autoRead);
	}
}
