package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import io.netty.channel.Channel;
import net.minecraft.client.Minecraft;
import sh.rikka.client.RikkaClient;

public final class ServerVersion {
	private static volatile ProtocolVersion current = ProtocolTranslator.NATIVE;
	private static volatile Channel session;

	private ServerVersion() {
	}

	public static ProtocolVersion current() {
		return current;
	}

	public static boolean isTranslated() {
		return current != ProtocolTranslator.NATIVE;
	}

	public static boolean atMost(ProtocolVersion version) {
		return current.olderThanOrEqualTo(version);
	}

	public static boolean olderThan(ProtocolVersion version) {
		return current.olderThan(version);
	}

	public static boolean atLeast(ProtocolVersion version) {
		return current.newerThanOrEqualTo(version);
	}

	public static boolean newerThan(ProtocolVersion version) {
		return current.newerThan(version);
	}

	public static boolean between(ProtocolVersion oldest, ProtocolVersion newest) {
		return current.betweenInclusive(oldest, newest);
	}

	static synchronized void enter(Channel channel, ProtocolVersion version) {
		session = channel;
		change(version);
		channel.closeFuture().addListener(closed -> leave(channel));
	}

	private static synchronized void leave(Channel channel) {
		if (session == channel) {
			session = null;
			change(ProtocolTranslator.NATIVE);
		}
	}

	private static void change(ProtocolVersion version) {
		ProtocolVersion previous = current;
		if (previous == version) {
			return;
		}
		current = version;
		RikkaClient.LOGGER.info("Server version {} -> {}", previous.getName(), version.getName());
		Minecraft.getInstance().execute(() -> RikkaClient.events().post(new ServerVersionEvent(previous, version)));
	}
}
