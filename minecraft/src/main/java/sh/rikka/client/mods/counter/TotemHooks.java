package sh.rikka.client.mods.counter;

import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import net.minecraft.world.entity.Entity;
import org.jspecify.annotations.Nullable;

public final class TotemHooks {
	private static final byte TOTEM_USED = 35;

	private TotemHooks() {
	}

	public static void entityEvent(ClientboundEntityEventPacket packet) {
		TotemCounterMod totems = TotemCounterMod.active();
		ClientLevel level = Minecraft.getInstance().level;
		if (totems == null || level == null || packet.getEventId() != TOTEM_USED) {
			return;
		}
		Entity entity = packet.getEntity(level);
		if (entity != null) {
			totems.popped(entity);
		}
	}

	public static @Nullable Component nametag(Entity entity, @Nullable Component vanilla) {
		TotemCounterMod totems = TotemCounterMod.active();
		return totems == null ? vanilla : totems.nametag(entity, vanilla);
	}

	public static Component tabName(UUID player, Component vanilla) {
		TotemCounterMod totems = TotemCounterMod.active();
		return totems == null ? vanilla : totems.tabName(player, vanilla);
	}
}
