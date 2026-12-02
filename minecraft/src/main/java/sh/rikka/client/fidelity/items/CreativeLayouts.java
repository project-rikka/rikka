package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Map;
import java.util.NavigableMap;
import java.util.TreeMap;
import org.jspecify.annotations.Nullable;

public final class CreativeLayouts {
	private static final NavigableMap<ProtocolVersion, String> FILES = new TreeMap<>(Map.ofEntries(
		Map.entry(ProtocolVersion.v1_7_6, "1.7.10"),
		Map.entry(ProtocolVersion.v1_8, "1.8.9"),
		Map.entry(ProtocolVersion.v1_9, "1.9.4"),
		Map.entry(ProtocolVersion.v1_10, "1.10.2"),
		Map.entry(ProtocolVersion.v1_11, "1.11.2"),
		Map.entry(ProtocolVersion.v1_12, "1.12.2"),
		Map.entry(ProtocolVersion.v1_13, "1.14.4"),
		Map.entry(ProtocolVersion.v1_15, "1.15.2"),
		Map.entry(ProtocolVersion.v1_16, "1.16.5"),
		Map.entry(ProtocolVersion.v1_17, "1.17.1"),
		Map.entry(ProtocolVersion.v1_18, "1.18.2")
	));

	private CreativeLayouts() {
	}

	public static @Nullable String fileFor(ProtocolVersion version) {
		if (version.newerThan(ProtocolVersion.v1_19_1)) {
			return null;
		}
		Map.Entry<ProtocolVersion, String> entry = FILES.floorEntry(version);
		return entry == null ? null : entry.getValue();
	}

	public static boolean usesNumericIds(ProtocolVersion version) {
		return version.olderThanOrEqualTo(ProtocolVersion.v1_12_2);
	}
}
