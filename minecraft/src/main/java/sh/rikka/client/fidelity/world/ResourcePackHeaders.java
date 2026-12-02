package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.server.packs.metadata.pack.PackFormat;
import sh.rikka.client.protocol.ServerVersion;

public final class ResourcePackHeaders {
	private static final String VERSION = "X-Minecraft-Version";
	private static final String VERSION_ID = "X-Minecraft-Version-ID";
	private static final String PACK_FORMAT = "X-Minecraft-Pack-Format";
	private static final String USER_AGENT = "User-Agent";
	private static final String USER_AGENT_PREFIX = "Minecraft Java/";

	private static final Map<ProtocolVersion, Release> RELEASES = new LinkedHashMap<>();

	static {
		release(ProtocolVersion.v1_7_6, "1.7.10", 1);
		release(ProtocolVersion.v1_8, "1.8.9", 1);
		release(ProtocolVersion.v1_9, "1.9", 2);
		release(ProtocolVersion.v1_9_1, "1.9.1", 2);
		release(ProtocolVersion.v1_9_2, "1.9.2", 2);
		release(ProtocolVersion.v1_9_3, "1.9.4", 2);
		release(ProtocolVersion.v1_10, "1.10.2", 2);
		release(ProtocolVersion.v1_11, "1.11", 3);
		release(ProtocolVersion.v1_11_1, "1.11.2", 3);
		release(ProtocolVersion.v1_12, "1.12", 3);
		release(ProtocolVersion.v1_12_1, "1.12.1", 3);
		release(ProtocolVersion.v1_12_2, "1.12.2", 3);
		release(ProtocolVersion.v1_13, "1.13", 4);
		release(ProtocolVersion.v1_13_1, "1.13.1", 4);
		release(ProtocolVersion.v1_13_2, "1.13.2", 4);
		release(ProtocolVersion.v1_14, "1.14", 4);
		release(ProtocolVersion.v1_14_1, "1.14.1", 4);
		release(ProtocolVersion.v1_14_2, "1.14.2", 4);
		release(ProtocolVersion.v1_14_3, "1.14.3", 4);
		release(ProtocolVersion.v1_14_4, "1.14.4", 4);
		release(ProtocolVersion.v1_15, "1.15", 5);
		release(ProtocolVersion.v1_15_1, "1.15.1", 5);
		release(ProtocolVersion.v1_15_2, "1.15.2", 5);
		release(ProtocolVersion.v1_16, "1.16", 5);
		release(ProtocolVersion.v1_16_1, "1.16.1", 5);
		release(ProtocolVersion.v1_16_2, "1.16.2", 6);
		release(ProtocolVersion.v1_16_3, "1.16.3", 6);
		release(ProtocolVersion.v1_16_4, "1.16.5", 6);
		release(ProtocolVersion.v1_17, "1.17", 7);
		release(ProtocolVersion.v1_17_1, "1.17.1", 7);
		release(ProtocolVersion.v1_18, "1.18.1", 8);
		release(ProtocolVersion.v1_18_2, "1.18.2", 8);
		release(ProtocolVersion.v1_19, "1.19", 9);
		release(ProtocolVersion.v1_19_1, "1.19.2", 9);
		release(ProtocolVersion.v1_19_3, "1.19.3", 12);
		release(ProtocolVersion.v1_19_4, "1.19.4", 13);
		release(ProtocolVersion.v1_20, "1.20.1", 15);
		release(ProtocolVersion.v1_20_2, "1.20.2", 18);
		release(ProtocolVersion.v1_20_3, "1.20.4", 22);
		release(ProtocolVersion.v1_20_5, "1.20.6", 32);
		release(ProtocolVersion.v1_21, "1.21.1", 34);
		release(ProtocolVersion.v1_21_2, "1.21.3", 42);
		release(ProtocolVersion.v1_21_4, "1.21.4", 46);
		release(ProtocolVersion.v1_21_5, "1.21.5", 55);
		release(ProtocolVersion.v1_21_6, "1.21.6", 63);
		release(ProtocolVersion.v1_21_7, "1.21.8", 64);
		release(ProtocolVersion.v1_21_9, "1.21.10", 69, 0);
		release(ProtocolVersion.v1_21_11, "1.21.11", 75, 0);
		release(ProtocolVersion.v26_1, "26.1.2", 84, 0);
		release(ProtocolVersion.v26_2, "26.2", 88, 0);
	}

	private ResourcePackHeaders() {
	}

	public static Map<String, String> forServer(Map<String, String> vanilla) {
		Release release = ServerVersion.isTranslated() ? RELEASES.get(ServerVersion.current()) : null;
		if (release == null) {
			return vanilla;
		}
		Map<String, String> headers = new LinkedHashMap<>(vanilla);
		headers.put(VERSION, release.name());
		headers.put(VERSION_ID, release.name());
		headers.put(PACK_FORMAT, release.packFormat());
		headers.put(USER_AGENT, USER_AGENT_PREFIX + release.name());
		if (ServerVersion.atMost(ProtocolVersion.v1_14_3)) {
			headers.remove(VERSION_ID);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			headers.remove(PACK_FORMAT);
			headers.remove(USER_AGENT);
		}
		return headers;
	}

	private static void release(ProtocolVersion version, String name, int major) {
		RELEASES.put(version, new Release(name, Integer.toString(major)));
	}

	private static void release(ProtocolVersion version, String name, int major, int minor) {
		RELEASES.put(version, new Release(name, PackFormat.of(major, minor).toString()));
	}

	private record Release(String name, String packFormat) {
	}
}
