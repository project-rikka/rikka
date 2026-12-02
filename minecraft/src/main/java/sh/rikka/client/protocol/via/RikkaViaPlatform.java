package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.configuration.AbstractViaConfig;
import com.viaversion.viaversion.platform.UserConnectionViaVersionPlatform;
import java.io.File;
import java.util.logging.Logger;
import net.fabricmc.loader.api.FabricLoader;
import sh.rikka.client.RikkaClient;

public final class RikkaViaPlatform extends UserConnectionViaVersionPlatform {
	private static final String CONFIG_FILE = "viaversion.yml";

	public RikkaViaPlatform(File dataFolder) {
		super(dataFolder);
	}

	@Override
	public Logger createLogger(String name) {
		return JulBridge.logger(name);
	}

	@Override
	public String getPlatformName() {
		return RikkaClient.NAME;
	}

	@Override
	public String getPlatformVersion() {
		return FabricLoader.getInstance()
			.getModContainer(RikkaClient.MOD_ID)
			.orElseThrow()
			.getMetadata()
			.getVersion()
			.getFriendlyString();
	}

	@Override
	protected AbstractViaConfig createConfig() {
		return new RikkaViaConfig(new File(getDataFolder(), CONFIG_FILE), getLogger());
	}
}
