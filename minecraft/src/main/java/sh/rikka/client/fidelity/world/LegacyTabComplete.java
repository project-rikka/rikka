package sh.rikka.client.fidelity.world;

import com.mojang.brigadier.suggestion.Suggestions;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.BlockPosition;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.Protocol1_12_2To1_13;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.storage.ProtocolStorables1_13;
import com.viaversion.viaversion.protocols.v1_12to1_12_1.packet.ServerboundPackets1_12_1;
import java.util.concurrent.CompletableFuture;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.BlockPos;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;
import sh.rikka.client.protocol.TranslatedConnection;

public final class LegacyTabComplete {
	private LegacyTabComplete() {
	}

	public static @Nullable CompletableFuture<Suggestions> request(String textBeforeCursor) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2) || textBeforeCursor.isEmpty()) {
			return null;
		}
		Minecraft minecraft = Minecraft.getInstance();
		ClientPacketListener listener = minecraft.getConnection();
		UserConnection user = listener == null ? null : ((TranslatedConnection) listener.getConnection()).rikka$user();
		if (user == null) {
			return null;
		}
		PlainCompletions.Expectation expectation = ((PlainCompletions) listener.getSuggestionsProvider()).rikka$expectCompletion();
		BlockPosition target = lookedAtBlock(minecraft);
		user.getChannel().eventLoop().execute(() -> send(user, expectation.id(), textBeforeCursor, target));
		return expectation.reply();
	}

	private static void send(UserConnection user, int id, String text, @Nullable BlockPosition target) {
		ProtocolStorables1_13 storables = user.storables(Protocol1_12_2To1_13.class);
		storables.tabCompleteTracker().setTransactionId(id);
		storables.tabCompleteTracker().setInput(text);
		try {
			PacketWrapper request = PacketWrapper.create(ServerboundPackets1_12_1.COMMAND_SUGGESTION, user);
			request.write(Types.STRING, text);
			request.write(Types.BOOLEAN, false);
			request.write(Types.OPTIONAL_POSITION1_8, target);
			request.sendToServer(Protocol1_12_2To1_13.class);
		} catch (Exception failure) {
			RikkaClient.LOGGER.error("failed to request a tab completion", failure);
		}
	}

	private static @Nullable BlockPosition lookedAtBlock(Minecraft minecraft) {
		if (minecraft.hitResult instanceof BlockHitResult hit && hit.getType() == HitResult.Type.BLOCK) {
			BlockPos position = hit.getBlockPos();
			return new BlockPosition(position.getX(), position.getY(), position.getZ());
		}
		return null;
	}
}
