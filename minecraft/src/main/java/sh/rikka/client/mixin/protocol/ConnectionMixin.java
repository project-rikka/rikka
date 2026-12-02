package sh.rikka.client.mixin.protocol;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import io.netty.channel.Channel;
import io.netty.channel.ChannelFuture;
import java.net.InetSocketAddress;
import net.minecraft.network.Connection;
import net.minecraft.server.network.EventLoopGroupHolder;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.TranslatedConnection;

@Mixin(Connection.class)
abstract class ConnectionMixin implements TranslatedConnection {
	@Shadow
	private Channel channel;

	@Unique
	private ProtocolVersion rikka$serverVersion = ProtocolTranslator.NATIVE;

	@Unique
	private @Nullable UserConnection rikka$user;

	@Inject(method = "connect", at = @At("HEAD"))
	private static void rikka$assignVersion(
		InetSocketAddress address, EventLoopGroupHolder eventLoopGroupHolder, Connection connection, CallbackInfoReturnable<ChannelFuture> callback
	) {
		ProtocolTranslator.assign(connection);
	}

	@Inject(method = "setupCompression", at = @At("RETURN"))
	private void rikka$reorderCompression(int threshold, boolean validateDecompressed, CallbackInfo callback) {
		ProtocolTranslator.compressionEnabled((Connection) (Object) this, this.channel);
	}

	@Override
	public ProtocolVersion rikka$serverVersion() {
		return this.rikka$serverVersion;
	}

	@Override
	public void rikka$setServerVersion(ProtocolVersion version) {
		this.rikka$serverVersion = version;
	}

	@Override
	public @Nullable UserConnection rikka$user() {
		return this.rikka$user;
	}

	@Override
	public void rikka$setUser(UserConnection user) {
		this.rikka$user = user;
	}

	@Override
	public void rikka$setAutoRead(boolean autoRead) {
		this.channel.config().setAutoRead(autoRead);
	}
}
