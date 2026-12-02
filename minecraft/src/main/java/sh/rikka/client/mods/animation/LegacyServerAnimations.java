package sh.rikka.client.mods.animation;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.protocol.ServerVersionEvent;

public final class LegacyServerAnimations {
	private static final ProtocolVersion NEWEST_LEGACY = ProtocolVersion.v1_8;

	private final OldAnimationsMod mod;

	public LegacyServerAnimations(OldAnimationsMod mod) {
		this.mod = mod;
	}

	@EventHandler
	private void onServerVersion(ServerVersionEvent event) {
		if (event.current().olderThanOrEqualTo(NEWEST_LEGACY) && this.mod.followsServerVersion()) {
			this.mod.engage();
		} else {
			this.mod.release();
		}
	}
}
