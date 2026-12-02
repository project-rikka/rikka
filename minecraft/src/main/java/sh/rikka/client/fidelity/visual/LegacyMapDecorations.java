package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;
import net.minecraft.resources.Identifier;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyMapDecorations {
	private static final String VANILLA_NAMESPACE = "minecraft";

	private static final List<Era> ERAS = List.of(
		new Era("legacy_1_19_4/", ProtocolVersion.v1_19_4, Set.of("woodland_mansion", "ocean_monument")),
		new Era("legacy_1_20_4/", ProtocolVersion.v1_20_3, Set.of("player", "player_off_map", "player_off_limits", "target_x", "white_banner")),
		new Era("legacy_26_2/", ProtocolVersion.v26_2, Set.of("player", "player_off_map", "player_off_limits", "woodland_mansion"))
	);

	private LegacyMapDecorations() {
	}

	public static Identifier sprite(Identifier vanilla) {
		if (!vanilla.getNamespace().equals(VANILLA_NAMESPACE)) {
			return vanilla;
		}

		for (Era era : ERAS) {
			if (ServerVersion.atMost(era.last())) {
				Identifier legacy = era.sprites().get(vanilla.getPath());
				if (legacy != null) {
					return legacy;
				}
			}
		}

		return vanilla;
	}

	private record Era(ProtocolVersion last, Map<String, Identifier> sprites) {
		Era(String directory, ProtocolVersion last, Set<String> paths) {
			this(last, paths.stream().collect(Collectors.toUnmodifiableMap(path -> path, path -> Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, directory + path))));
		}
	}
}
