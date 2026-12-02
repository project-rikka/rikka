package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.Via;
import com.viaversion.viaversion.api.protocol.ProtocolManager;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.protocol.ProtocolManagerImpl;
import java.io.File;
import java.util.logging.Logger;
import net.raphimc.vialegacy.ViaLegacy;
import net.raphimc.vialegacy.ViaLegacyConfig;
import net.raphimc.vialegacy.platform.ViaLegacyPlatform;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.Protocolr1_7_6_10Tor1_8;

public final class RikkaViaLegacyPlatform implements ViaLegacyPlatform {
	private static final String CONFIG_FILE = "vialegacy.yml";

	private final Logger logger = Via.getPlatform().createLogger("ViaLegacy");

	public RikkaViaLegacyPlatform() {
		this.init(new File(this.getDataFolder(), CONFIG_FILE));
		Via.getManager().addPostEnableListener(() -> {
			ProtocolManager protocols = Via.getManager().getProtocolManager();
			protocols.setMaxProtocolPathSize(Integer.MAX_VALUE);
			protocols.setMaxPathDeltaIncrease(-1);
			((ProtocolManagerImpl) protocols).refreshVersions();
		});
	}

	@Override
	public void init(net.raphimc.vialegacy.platform.ViaLegacyConfig config) {
		config.reload();
		Via.getManager().getConfigurationProvider().register(config);
		ViaLegacy.init(this, config);
		Via.getManager().getSubPlatforms().add(ViaLegacy.IMPL_VERSION);
		Via.getManager().getProtocolManager().registerProtocol(new Protocolr1_7_6_10Tor1_8(), ProtocolVersion.v1_8, ProtocolVersion.v1_7_6);
	}

	@Override
	public void init(File configFile) {
		this.init(new ViaLegacyConfig(configFile, this.getLogger()));
	}

	@Override
	public Logger getLogger() {
		return this.logger;
	}

	@Override
	public File getDataFolder() {
		return Via.getPlatform().getDataFolder();
	}
}
