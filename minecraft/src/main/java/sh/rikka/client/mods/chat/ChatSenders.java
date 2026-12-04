package sh.rikka.client.mods.chat;

import java.util.Optional;
import java.util.UUID;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.HoverEvent;
import net.minecraft.network.chat.Style;
import net.minecraft.world.entity.EntityTypes;
import org.jspecify.annotations.Nullable;

final class ChatSenders {
	private static final Pattern NAME = Pattern.compile("[A-Za-z0-9_]{1,16}");
	private static final String DELIMITERS = ":>»›→";
	private static final int PREFIX_LIMIT = 64;

	private @Nullable Component announced;
	private @Nullable UUID announcedSender;

	void announce(Component decorated, Optional<UUID> sender) {
		this.announced = decorated;
		this.announcedSender = sender.orElse(null);
	}

	@Nullable PlayerInfo of(Component content) {
		ClientPacketListener connection = Minecraft.getInstance().getConnection();
		if (connection == null) {
			return null;
		}
		UUID announcedId = content == this.announced ? this.announcedSender : null;
		if (announcedId != null) {
			PlayerInfo info = connection.getPlayerInfo(announcedId);
			if (info != null) {
				return info;
			}
		}
		String text = content.getString();
		int prefixEnd = prefixEnd(text);
		if (prefixEnd < 0) {
			return null;
		}
		UUID hovered = hoveredPlayer(content);
		if (hovered != null) {
			PlayerInfo info = connection.getPlayerInfo(hovered);
			if (info != null) {
				return info;
			}
		}
		return named(text.substring(0, prefixEnd), connection);
	}

	private static int prefixEnd(String text) {
		int limit = Math.min(text.length(), PREFIX_LIMIT);
		for (int index = 0; index < limit; index++) {
			if (DELIMITERS.indexOf(text.charAt(index)) >= 0) {
				return index;
			}
		}
		return -1;
	}

	private static @Nullable UUID hoveredPlayer(Component content) {
		return content.visit((Style style, String text) -> {
			if (style.getHoverEvent() instanceof HoverEvent.ShowEntity show && show.entity().type == EntityTypes.PLAYER) {
				return Optional.of(show.entity().uuid);
			}
			return Optional.empty();
		}, Style.EMPTY).orElse(null);
	}

	private static @Nullable PlayerInfo named(String prefix, ClientPacketListener connection) {
		Matcher matcher = NAME.matcher(prefix);
		PlayerInfo found = null;
		while (matcher.find()) {
			PlayerInfo info = connection.getPlayerInfo(matcher.group());
			if (info != null) {
				found = info;
			}
		}
		return found;
	}
}
