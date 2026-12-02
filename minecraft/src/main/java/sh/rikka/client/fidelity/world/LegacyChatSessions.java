package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.ProfileKey;
import com.viaversion.viaversion.api.minecraft.signature.storage.ChatSession1_19_0;
import com.viaversion.viaversion.api.minecraft.signature.storage.ChatSession1_19_1;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.security.PrivateKey;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.world.entity.player.ProfileKeyPair;
import net.minecraft.world.entity.player.ProfilePublicKey;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyChatSessions {
	private LegacyChatSessions() {
	}

	public static void install(Minecraft minecraft, UserConnection user) {
		if (!ServerVersion.between(ProtocolVersion.v1_19, ProtocolVersion.v1_19_1)) {
			return;
		}
		ProfileKeyPair keyPair = minecraft.getProfileKeyPairManager().prepareKeyPair().join().orElse(null);
		if (keyPair == null) {
			RikkaClient.LOGGER.error("no profile key pair, servers that enforce secure profiles will reject chat");
			return;
		}
		ProfilePublicKey.Data data = keyPair.publicKey().data();
		PrivateKey privateKey = keyPair.privateKey();
		long expiresAt = data.expiresAt().toEpochMilli();
		byte[] publicKey = data.key().getEncoded();
		UUID profileId = minecraft.getUser().getProfileId();
		user.put(new ChatSession1_19_1(profileId, privateKey, new ProfileKey(expiresAt, publicKey, data.keySignature())));
		if (ServerVersion.current() == ProtocolVersion.v1_19) {
			byte[] legacySignature = LegacyKeySignatures.of(data);
			if (legacySignature == null) {
				RikkaClient.LOGGER.error("no legacy key signature, 1.19 servers that enforce secure profiles will reject chat");
				return;
			}
			user.put(new ChatSession1_19_0(profileId, privateKey, new ProfileKey(expiresAt, publicKey, legacySignature)));
		}
	}
}
