package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.configuration.AbstractViaConfig;
import java.io.File;
import java.util.List;
import java.util.logging.Logger;

final class RikkaViaConfig extends AbstractViaConfig {
	private static final List<String> CLIENT_DECIDED = List.of(
		"check-for-updates",
		"simulate-pt",
		"shield-blocking",
		"no-delay-shield-blocking",
		"show-shield-when-sword-in-hand",
		"handle-invalid-item-count",
		"chunk-border-fix",
		"fix-infested-block-breaking",
		"send-player-details",
		"send-server-details",
		"fix-1_21-placement-rotation",
		"team-colour-fix",
		"cancel-swing-in-inventory",
		"cancel-block-sounds",
		"use-1_8-hitbox-margin",
		"left-handed-handling"
	);

	RikkaViaConfig(File file, Logger logger) {
		super(file, logger);
	}

	@Override
	public List<String> getUnsupportedOptions() {
		List<String> unsupported = super.getUnsupportedOptions();
		unsupported.addAll(CLIENT_DECIDED);
		return unsupported;
	}

	@Override
	public boolean isCheckForUpdates() {
		return false;
	}

	@Override
	public boolean isSimulatePlayerTick() {
		return false;
	}

	@Override
	public boolean isShieldBlocking() {
		return false;
	}

	@Override
	public boolean isNoDelayShieldBlocking() {
		return true;
	}

	@Override
	public boolean isShowShieldWhenSwordInHand() {
		return false;
	}

	@Override
	public boolean handleInvalidItemCount() {
		return true;
	}

	@Override
	public boolean isChunkBorderFix() {
		return true;
	}

	@Override
	public boolean isInfestedBlocksFix() {
		return false;
	}

	@Override
	public boolean sendPlayerDetails() {
		return false;
	}

	@Override
	public boolean sendServerDetails() {
		return false;
	}

	@Override
	public boolean fix1_21PlacementRotation() {
		return false;
	}

	@Override
	public boolean is1_13TeamColourFix() {
		return false;
	}

	@Override
	public boolean cancelSwingInInventory() {
		return false;
	}

	@Override
	public boolean cancelBlockSounds() {
		return false;
	}

	@Override
	public boolean use1_8HitboxMargin() {
		return false;
	}

	@Override
	public boolean isLeftHandedHandling() {
		return true;
	}
}
