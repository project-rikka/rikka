package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import sh.rikka.client.protocol.ServerVersion;

public final class EntityAuthority {
	private EntityAuthority() {
	}

	public static boolean isLocallyControlled(Entity entity) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8) && entity instanceof AbstractBoat) {
			return false;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_19_3)) {
			return entity.getControllingPassenger() instanceof Player player && player.isLocalPlayer();
		}
		return entity.isLocalInstanceAuthoritative();
	}
}
