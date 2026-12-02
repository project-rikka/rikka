package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.protocols.v1_15_2to1_16.provider.PlayerAbilitiesProvider;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.player.Abilities;

final class AbilitiesProvider extends PlayerAbilitiesProvider {
	@Override
	public float getFlyingSpeed(UserConnection connection) {
		return abilities().getFlyingSpeed();
	}

	@Override
	public float getWalkingSpeed(UserConnection connection) {
		return abilities().getWalkingSpeed();
	}

	private static Abilities abilities() {
		LocalPlayer player = Minecraft.getInstance().player;
		return player == null ? new Abilities() : player.getAbilities();
	}
}
