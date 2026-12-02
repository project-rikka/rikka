package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.Via;
import com.viaversion.viaversion.api.minecraft.signature.SignableCommandArgumentsProvider;
import com.viaversion.viaversion.api.platform.ViaPlatformLoader;
import com.viaversion.viaversion.api.platform.providers.ViaProviders;
import com.viaversion.viaversion.api.protocol.version.VersionProvider;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.provider.PlayerLookTargetProvider;
import com.viaversion.viaversion.protocols.v1_15_2to1_16.provider.PlayerAbilitiesProvider;
import com.viaversion.viaversion.protocols.v1_8to1_9.provider.CompressionProvider;
import com.viaversion.viaversion.protocols.v1_8to1_9.provider.HandItemProvider;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.provider.GameProfileFetcher;

public final class RikkaPlatformLoader implements ViaPlatformLoader {
	@Override
	public void load() {
		ViaProviders providers = Via.getManager().getProviders();
		providers.use(VersionProvider.class, new ServerVersionProvider());
		providers.use(HandItemProvider.class, new UsedItemProvider());
		providers.use(PlayerLookTargetProvider.class, new LookTargetProvider());
		providers.use(PlayerAbilitiesProvider.class, new AbilitiesProvider());
		providers.use(SignableCommandArgumentsProvider.class, new CommandArgumentsProvider());
		providers.use(CompressionProvider.class, new PlayCompressionProvider());
		providers.use(GameProfileFetcher.class, new MojangProfileFetcher());
	}

	@Override
	public void unload() {
	}
}
