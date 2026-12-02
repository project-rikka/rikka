package sh.rikka.client.fidelity.world;

import com.mojang.authlib.services.response.KeyPairResponse;
import java.util.Collections;
import java.util.Map;
import java.util.WeakHashMap;
import net.minecraft.world.entity.player.ProfilePublicKey;
import org.jspecify.annotations.Nullable;

public final class LegacyKeySignatures {
	private static final Map<KeyPairResponse, byte[]> BY_RESPONSE = Collections.synchronizedMap(new WeakHashMap<>());
	private static final Map<ProfilePublicKey.Data, byte[]> BY_KEY = Collections.synchronizedMap(new WeakHashMap<>());

	private LegacyKeySignatures() {
	}

	public static void remember(KeyPairResponse response, byte[] signature) {
		BY_RESPONSE.put(response, signature);
	}

	public static void carry(KeyPairResponse response, ProfilePublicKey.Data key) {
		byte[] signature = BY_RESPONSE.get(response);
		if (signature != null) {
			BY_KEY.put(key, signature);
		}
	}

	public static byte @Nullable [] of(ProfilePublicKey.Data key) {
		return BY_KEY.get(key);
	}
}
