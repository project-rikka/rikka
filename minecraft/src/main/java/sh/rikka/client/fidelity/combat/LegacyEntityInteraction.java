package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.GameType;
import net.minecraft.world.phys.Vec3;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyEntityInteraction {
	private LegacyEntityInteraction() {
	}

	public static boolean isEmulated() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	public static void send(Player player, Entity entity, InteractionHand hand, Vec3 location, GameType mode) {
		boolean secondaryAction = player.isShiftKeyDown();
		EmulatedPackets.interactAt(entity.getId(), hand, location, secondaryAction);
		if (!endsAtInteractAt(player, entity, hand, mode)) {
			EmulatedPackets.interact(entity.getId(), hand, secondaryAction);
		}
	}

	public static boolean endsAtInteractAt(Player player, Entity entity, InteractionHand hand, GameType mode) {
		if (mode == GameType.SPECTATOR || !(entity instanceof ArmorStand stand) || stand.isMarker()) {
			return false;
		}
		return ServerVersion.atMost(ProtocolVersion.v1_10) || !player.getItemInHand(hand).is(Items.NAME_TAG);
	}

	public static void sendSecondaryActionWithAttack(Player player) {
		if (isEmulated()) {
			EmulatedPackets.secondaryActionOfNextAttack(player.isShiftKeyDown());
		}
	}
}
