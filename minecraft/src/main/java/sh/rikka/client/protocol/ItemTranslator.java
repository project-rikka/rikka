package sh.rikka.client.protocol;

import com.mojang.authlib.GameProfile;
import com.viaversion.viaversion.api.Via;
import com.viaversion.viaversion.api.connection.ProtocolInfo;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.protocol.ProtocolPathEntry;
import com.viaversion.viaversion.api.protocol.ProtocolPipeline;
import com.viaversion.viaversion.api.protocol.packet.Direction;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.packet.State;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Type;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.api.type.types.version.VersionedTypes;
import com.viaversion.viaversion.connection.UserConnectionImpl;
import com.viaversion.viaversion.protocol.ProtocolPipelineImpl;
import com.viaversion.viaversion.protocols.v26_2to26_3.packet.ServerboundPackets26_3;
import io.netty.buffer.Unpooled;
import io.netty.channel.embedded.EmbeddedChannel;
import java.util.List;
import java.util.NavigableMap;
import java.util.TreeMap;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.world.item.ItemStack;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.types.Types1_7_6;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;

public final class ItemTranslator {
	private static final NavigableMap<ProtocolVersion, Type<Item>> SERVERBOUND_ITEMS = new TreeMap<>();

	static {
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_7_6, Types1_7_6.ITEM);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_12_2, Types.ITEM1_8);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_13_1, Types.ITEM1_13);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_20, Types.ITEM1_13_2);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_20_3, Types.ITEM1_20_2);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_20_5, VersionedTypes.V1_20_5.item);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21, VersionedTypes.V1_21.item);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_2, VersionedTypes.V1_21_2.item);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_4, VersionedTypes.V1_21_4.item);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_5, VersionedTypes.V1_21_5.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_7, VersionedTypes.V1_21_6.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_9, VersionedTypes.V1_21_9.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v1_21_11, VersionedTypes.V1_21_11.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v26_1, VersionedTypes.V26_1.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v26_2, VersionedTypes.V26_2.lengthPrefixedItem);
		SERVERBOUND_ITEMS.put(ProtocolVersion.v26_3, VersionedTypes.V26_3.lengthPrefixedItem);
	}

	private ItemTranslator() {
	}

	public static @Nullable Item toServer(ItemStack stack, ProtocolVersion version) {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		if (listener == null) {
			return null;
		}
		UserConnection user = offlineConnection(version);
		try {
			RegistryFriendlyByteBuf buffer = new RegistryFriendlyByteBuf(Unpooled.buffer(), listener.registryAccess());
			buffer.writeShort(0);
			ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC.encode(buffer, stack);
			PacketWrapper slot = PacketWrapper.create(ServerboundPackets26_3.SET_CREATIVE_MODE_SLOT, buffer, user);
			user.getProtocolInfo().getPipeline().transform(Direction.SERVERBOUND, State.PLAY, slot);
			slot.read(Types.SHORT);
			return slot.read(SERVERBOUND_ITEMS.ceilingEntry(version).getValue());
		} catch (Exception failure) {
			RikkaClient.LOGGER.error("failed to translate {} for {}", stack, version.getName(), failure);
			return null;
		}
	}

	private static UserConnection offlineConnection(ProtocolVersion server) {
		UserConnection user = new UserConnectionImpl(new EmbeddedChannel(), true);
		ProtocolPipeline pipeline = new ProtocolPipelineImpl(user);
		List<ProtocolPathEntry> path = Via.getManager().getProtocolManager().getProtocolPath(ProtocolTranslator.NATIVE, server);
		if (path != null) {
			for (ProtocolPathEntry entry : path) {
				pipeline.add(entry.protocol());
				entry.protocol().init(user);
			}
		}
		ProtocolInfo info = user.getProtocolInfo();
		info.setState(State.PLAY);
		info.setProtocolVersion(ProtocolTranslator.NATIVE);
		info.setServerProtocolVersion(server);
		LocalPlayer player = Minecraft.getInstance().player;
		if (player != null) {
			GameProfile profile = player.getGameProfile();
			info.setUsername(profile.name());
			info.setUuid(profile.id());
		}
		return user;
	}
}
