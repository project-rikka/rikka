package sh.rikka.client.protocol;

import com.viaversion.viaversion.ViaManagerImpl;
import com.viaversion.viaversion.api.Via;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.protocol.version.VersionType;
import com.viaversion.viaversion.platform.NoopInjector;
import com.viaversion.viaversion.platform.ViaChannelInitializer;
import com.viaversion.viaversion.platform.ViaDecodeHandler;
import com.viaversion.viaversion.platform.ViaEncodeHandler;
import io.netty.channel.Channel;
import io.netty.channel.ChannelPipeline;
import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.function.Supplier;
import net.minecraft.SharedConstants;
import net.minecraft.network.Connection;
import net.minecraft.network.HandlerNames;
import net.raphimc.vialegacy.api.LegacyProtocolVersion;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.netty.NoReadFlowControlHandler;
import sh.rikka.client.protocol.via.RikkaPlatformLoader;
import sh.rikka.client.protocol.via.RikkaViaLegacyPlatform;
import sh.rikka.client.protocol.via.RikkaViaPlatform;

public final class ProtocolTranslator {
	public static final ProtocolVersion NATIVE = ProtocolVersion.v26_3;
	public static final ProtocolVersion OLDEST = ProtocolVersion.v1_7_6;

	private static final String LOADER_THREAD = "Rikka Protocol Loader";
	private static final ScopedValue<ProtocolVersion> CONNECTING = ScopedValue.newInstance();
	private static final CompletableFuture<ViaManagerImpl> MANAGER = new CompletableFuture<>();
	private static final List<ProtocolVersion> LEGACY_NAMES = LegacyProtocolVersion.PROTOCOLS;
	private static final List<ProtocolVersion> SUPPORTED = ProtocolVersion.getProtocols().stream()
		.filter(version -> !LEGACY_NAMES.contains(version) && isSupported(version))
		.sorted((left, right) -> right.compareTo(left))
		.toList();

	private ProtocolTranslator() {
	}

	public static void start(Path dataFolder) {
		if (SharedConstants.getProtocolVersion() != NATIVE.getOriginalVersion()) {
			throw new IllegalStateException("the game speaks protocol " + SharedConstants.getProtocolVersion() + ", the translator " + NATIVE);
		}
		Thread loader = new Thread(() -> {
			try {
				MANAGER.complete((ViaManagerImpl) ViaManagerImpl.initAndLoad(
					new RikkaViaPlatform(dataFolder.toFile()),
					new NoopInjector(),
					null,
					new RikkaPlatformLoader(),
					RikkaViaLegacyPlatform::new
				));
			} catch (Throwable failure) {
				RikkaClient.LOGGER.error("failed to load the protocol translator", failure);
				if (Via.isLoaded()) {
					destroy((ViaManagerImpl) Via.getManager());
				}
				MANAGER.completeExceptionally(failure);
			}
		}, LOADER_THREAD);
		loader.setDaemon(true);
		loader.start();
	}

	public static void stop() {
		MANAGER.thenAccept(ProtocolTranslator::destroy);
	}

	private static void destroy(ViaManagerImpl manager) {
		try {
			manager.destroy();
		} catch (RuntimeException failure) {
			RikkaClient.LOGGER.error("failed to stop the protocol translator", failure);
		}
	}

	private static void awaitReady() {
		try {
			MANAGER.join();
		} catch (CompletionException failure) {
			throw new IllegalStateException("the protocol translator failed to load", failure.getCause());
		}
	}

	public static List<ProtocolVersion> supportedVersions() {
		return SUPPORTED;
	}

	public static boolean isSupported(ProtocolVersion version) {
		return version.getVersionType() == VersionType.RELEASE
			&& version.isKnown()
			&& version.newerThanOrEqualTo(OLDEST)
			&& version.olderThanOrEqualTo(NATIVE);
	}

	public static <T> T connecting(ProtocolVersion version, Supplier<T> connect) {
		if (version != NATIVE) {
			awaitReady();
		}
		return ScopedValue.where(CONNECTING, version).call(connect::get);
	}

	public static void assign(Connection connection) {
		((TranslatedConnection) connection).rikka$setServerVersion(CONNECTING.orElse(NATIVE));
	}

	public static void inject(Channel channel, Connection connection) {
		TranslatedConnection translated = (TranslatedConnection) connection;
		ProtocolVersion version = translated.rikka$serverVersion();
		if (version == NATIVE) {
			return;
		}
		channel.attr(ConnectionAttributes.SERVER_VERSION).set(version);
		channel.attr(ConnectionAttributes.CONNECTION).set(connection);
		UserConnection user = ViaChannelInitializer.createUserConnection(channel, true);
		translated.rikka$setUser(user);
		ChannelPipeline pipeline = channel.pipeline();
		pipeline.addBefore(HandlerNames.INBOUND_CONFIG, ViaDecodeHandler.NAME, new ViaDecodeHandler(user));
		pipeline.addBefore(HandlerNames.ENCODER, ViaEncodeHandler.NAME, new ViaEncodeHandler(user));
		pipeline.addAfter(ViaDecodeHandler.NAME, NoReadFlowControlHandler.NAME, new NoReadFlowControlHandler());
	}

	public static ProtocolVersion serverVersion(Channel channel) {
		ProtocolVersion version = channel.attr(ConnectionAttributes.SERVER_VERSION).get();
		return version == null ? NATIVE : version;
	}

	public static ProtocolVersion serverVersion(Connection connection) {
		return ((TranslatedConnection) connection).rikka$serverVersion();
	}

	public static boolean switchesPhasesOnMainThread(ProtocolVersion version) {
		return version.olderThanOrEqualTo(ProtocolVersion.v1_20_3);
	}

	public static void compressionEnabled(Connection connection, Channel channel) {
		if (((TranslatedConnection) connection).rikka$user() != null) {
			ViaChannelInitializer.reorderPipeline(channel.pipeline(), HandlerNames.COMPRESS, HandlerNames.DECOMPRESS);
		}
	}

	public static void entered(Channel channel, ProtocolVersion version) {
		ServerVersion.enter(channel, version);
	}
}
