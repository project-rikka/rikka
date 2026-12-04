package sh.rikka.client.mods.vanillahud;

import java.util.List;
import java.util.UUID;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.BossHealthOverlay;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.LerpingBossEvent;
import net.minecraft.client.gui.components.toasts.SystemToast;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.multiplayer.chat.GuiMessageSource;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundBossEventPacket;
import net.minecraft.world.BossEvent;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.ScoreHolder;
import net.minecraft.world.scores.Scoreboard;
import net.minecraft.world.scores.criteria.ObjectiveCriteria;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.mixin.chat.ChatComponentAccessor;

final class VanillaPreview {
	private static final String PREFIX = VanillaHud.TRANSLATION_PREFIX + "preview.";
	private static final String[] SCOREBOARD_NAMES = {"Rikka", "Steve", "Alex", "Notch"};
	private static final int[] SCOREBOARD_SCORES = {42, 27, 15, 3};
	private static final float BOSS_PROGRESS = 0.65F;
	private static final String OBJECTIVE_NAME = "rikka_preview";
	private static final String CHAT_REPLY_SENDER = "Steve";
	private static final String CHAT_MESSAGE_SENDER = "Rikka";
	private static final String CHAT_JOINED_PLAYER = "Alex";

	private static @Nullable BossHealthOverlay bossOverlay;
	private static @Nullable Objective objective;

	private VanillaPreview() {
	}

	static void chat(ChatComponent chat, Runnable draw) {
		List<GuiMessage.Line> lines = ((ChatComponentAccessor) chat).rikka$trimmedMessages();
		if (!lines.isEmpty()) {
			draw.run();
			return;
		}
		lines.add(chatLine(playerMessage(CHAT_REPLY_SENDER, "chat_reply"), GuiMessageSource.PLAYER));
		lines.add(chatLine(playerMessage(CHAT_MESSAGE_SENDER, "chat_message"), GuiMessageSource.PLAYER));
		lines.add(chatLine(
			Component.translatable("multiplayer.player.joined", CHAT_JOINED_PLAYER).withStyle(ChatFormatting.YELLOW),
			GuiMessageSource.SYSTEM_SERVER
		));
		try {
			draw.run();
		} finally {
			lines.clear();
		}
	}

	private static Component playerMessage(String sender, String key) {
		return Component.translatable("chat.type.text", Component.literal(sender), Component.translatable(PREFIX + key));
	}

	private static GuiMessage.Line chatLine(Component content, GuiMessageSource source) {
		GuiMessage message = new GuiMessage(0, content, null, source, null);
		return new GuiMessage.Line(message, content.getVisualOrderText(), true);
	}

	static Component title() {
		return Component.translatable(PREFIX + "title");
	}

	static Component subtitle() {
		return Component.translatable(PREFIX + "subtitle");
	}

	static Component actionBar() {
		return Component.translatable(PREFIX + "action_bar");
	}

	static BossHealthOverlay bossOverlay() {
		BossHealthOverlay overlay = bossOverlay;
		if (overlay == null) {
			overlay = new BossHealthOverlay(Minecraft.getInstance());
			BossEvent event = new LerpingBossEvent(
				UUID.randomUUID(),
				Component.translatable(PREFIX + "boss_bar"),
				BOSS_PROGRESS,
				BossEvent.BossBarColor.PURPLE,
				BossEvent.BossBarOverlay.PROGRESS,
				false,
				false,
				false
			);
			overlay.update(ClientboundBossEventPacket.createAddPacket(event));
			bossOverlay = overlay;
		}
		return overlay;
	}

	static Objective scoreboard() {
		Objective shown = objective;
		if (shown == null) {
			Scoreboard scoreboard = new Scoreboard();
			shown = scoreboard.addObjective(
				OBJECTIVE_NAME,
				ObjectiveCriteria.DUMMY,
				Component.translatable(PREFIX + "scoreboard"),
				ObjectiveCriteria.RenderType.INTEGER,
				false,
				null
			);
			for (int index = 0; index < SCOREBOARD_NAMES.length; index++) {
				scoreboard.getOrCreatePlayerScore(ScoreHolder.forNameOnly(SCOREBOARD_NAMES[index]), shown).set(SCOREBOARD_SCORES[index]);
			}
			objective = shown;
		}
		return shown;
	}

	static SystemToast toast() {
		return new SystemToast(SystemToast.SystemToastId.NARRATOR_TOGGLE, Component.translatable(PREFIX + "toast"), Component.translatable(PREFIX + "toast_message"));
	}
}
