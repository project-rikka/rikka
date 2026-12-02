package sh.rikka.client.protocol.via;

import com.mojang.authlib.DiscoveryService;
import com.mojang.authlib.GameProfileRepository;
import com.mojang.authlib.minecraft.SessionService;
import com.mojang.authlib.properties.Property;
import com.mojang.authlib.services.MinecraftServicesDiscoveryService;
import com.mojang.authlib.services.ProfileNotFoundException;
import com.mojang.authlib.services.ProfileResult;
import com.viaversion.viaversion.api.minecraft.GameProfile;
import java.net.Proxy;
import java.util.UUID;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.provider.GameProfileFetcher;

final class MojangProfileFetcher extends GameProfileFetcher {
	private final GameProfileRepository repository;
	private final SessionService sessions;

	MojangProfileFetcher() {
		DiscoveryService discovery = MinecraftServicesDiscoveryService.create(Proxy.NO_PROXY);
		this.repository = discovery.createProfileRepository();
		this.sessions = discovery.createMinecraftSessionService();
	}

	@Override
	public UUID loadMojangUuid(String playerName) {
		return this.repository.findProfileByName(playerName).orElseThrow(ProfileNotFoundException::new).id();
	}

	@Override
	public GameProfile loadGameProfile(UUID uuid) {
		ProfileResult result = this.sessions.fetchProfile(uuid, true);
		if (result == null) {
			throw new ProfileNotFoundException();
		}
		com.mojang.authlib.GameProfile profile = result.profile();
		GameProfile.Property[] properties = profile.properties().values().stream()
			.map(MojangProfileFetcher::property)
			.toArray(GameProfile.Property[]::new);
		return new GameProfile(profile.name(), profile.id(), properties);
	}

	private static GameProfile.Property property(Property property) {
		return new GameProfile.Property(property.name(), property.value(), property.signature());
	}
}
