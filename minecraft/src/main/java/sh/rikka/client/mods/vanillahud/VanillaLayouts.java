package sh.rikka.client.mods.vanillahud;

import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.LerpingBossEvent;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.gui.components.toasts.Toast;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.numbers.NumberFormat;
import net.minecraft.network.chat.numbers.StyledFormat;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.util.Mth;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.PlayerScoreEntry;
import net.minecraft.world.scores.PlayerTeam;
import net.minecraft.world.scores.ReadOnlyScoreInfo;
import net.minecraft.world.scores.ScoreHolder;
import net.minecraft.world.scores.Scoreboard;
import net.minecraft.world.scores.criteria.ObjectiveCriteria;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.mixin.vanillahud.PlayerTabOverlayAccessor;

final class VanillaLayouts {
	private static final int BOSS_BAR_WIDTH = 182;
	private static final int BOSS_BAR_FIRST_BASELINE = 12;
	private static final int BOSS_BAR_STEP = 19;
	private static final int BOSS_BAR_TEXT_ABOVE = 9;
	private static final int BOSS_BAR_HEIGHT = 5;
	private static final int SCOREBOARD_LINE = 9;
	private static final int SCOREBOARD_LINES = 15;
	private static final int SCOREBOARD_PADDING = 3;
	private static final int SCOREBOARD_HEADER = 10;
	private static final Comparator<PlayerScoreEntry> SCORE_ORDER = Comparator.comparing(PlayerScoreEntry::value)
		.reversed()
		.thenComparing(PlayerScoreEntry::owner, String.CASE_INSENSITIVE_ORDER);
	private static final int TAB_MARGIN = 50;
	private static final int TAB_TOP = 9;
	private static final int TAB_COLUMN_GAP = 5;
	private static final int TAB_MAX_ROWS = PlayerTabOverlay.MAX_ROWS_PER_COL;
	private static final int TAB_HEARTS_WIDTH = 90;
	private static final int TAB_SLOT_PADDING = 13;
	private static final int TAB_HEAD = 9;
	private static final int TAB_LINE = 9;
	private static final int TITLE_SCALE = 4;
	private static final int TITLE_TOP = -12;
	private static final int TITLE_BOTTOM = 1;
	private static final int SUBTITLE_SCALE = 2;
	private static final int SUBTITLE_BOTTOM = 16;
	private static final int BACKDROP = 2;
	private static final int ACTION_BAR_BASELINE = 68;
	private static final int ACTION_BAR_TOP = -6;
	private static final int ACTION_BAR_BOTTOM = 7;
	private static final int CHAT_BOTTOM_MARGIN = 40;
	private static final int CHAT_PADDING = 12;
	private static final int HOTBAR_HALF_WIDTH = 120;
	private static final int HOTBAR_SURVIVAL_TOP = 61;
	private static final int HOTBAR_TOP = 47;

	private VanillaLayouts() {
	}

	static GuiRect bossBar(Font font, int guiWidth, int guiHeight, Collection<LerpingBossEvent> events) {
		int shown = 0;
		int width = BOSS_BAR_WIDTH;
		int baseline = BOSS_BAR_FIRST_BASELINE;
		for (LerpingBossEvent event : events) {
			shown++;
			width = Math.max(width, font.width(event.getName()));
			baseline += BOSS_BAR_STEP;
			if (baseline >= guiHeight / 3) {
				break;
			}
		}
		if (shown == 0) {
			return GuiRect.EMPTY;
		}
		int lastBaseline = BOSS_BAR_FIRST_BASELINE + (shown - 1) * BOSS_BAR_STEP;
		float top = BOSS_BAR_FIRST_BASELINE - BOSS_BAR_TEXT_ABOVE;
		return new GuiRect(guiWidth / 2 - width / 2, top, width, lastBaseline + BOSS_BAR_HEIGHT - top);
	}

	static GuiRect scoreboard(Font font, Objective objective, int guiWidth, int guiHeight) {
		Scoreboard scoreboard = objective.getScoreboard();
		NumberFormat format = objective.numberFormatOrDefault(StyledFormat.SIDEBAR_DEFAULT);
		List<PlayerScoreEntry> entries = scoreboard.listPlayerScores(objective)
			.stream()
			.filter(entry -> !entry.isHidden())
			.sorted(SCORE_ORDER)
			.limit(SCOREBOARD_LINES)
			.toList();
		int spacer = font.width(": ");
		int width = font.width(objective.getDisplayName());
		for (PlayerScoreEntry entry : entries) {
			Component name = PlayerTeam.formatNameForTeam(scoreboard.getPlayersTeam(entry.owner()), entry.ownerName());
			int scoreWidth = font.width(entry.formatValue(format));
			width = Math.max(width, font.width(name) + (scoreWidth > 0 ? spacer + scoreWidth : 0));
		}
		int height = entries.size() * SCOREBOARD_LINE;
		int bottom = guiHeight / 2 + height / 3;
		int left = guiWidth - width - SCOREBOARD_PADDING;
		return GuiRect.ofEdges(left - 2, bottom - height - SCOREBOARD_HEADER, guiWidth - 1, bottom);
	}

	static GuiRect tabList(Minecraft minecraft, PlayerTabOverlay overlay, int guiWidth, Scoreboard scoreboard, @Nullable Objective objective) {
		PlayerTabOverlayAccessor accessor = (PlayerTabOverlayAccessor) overlay;
		Font font = minecraft.font;
		List<PlayerInfo> players = accessor.rikka$playerInfos();
		int spacer = font.width(" ");
		boolean hearts = objective != null && objective.getRenderType() == ObjectiveCriteria.RenderType.HEARTS;
		int nameWidth = 0;
		int scoreWidth = 0;
		for (PlayerInfo player : players) {
			nameWidth = Math.max(nameWidth, font.width(overlay.getNameForDisplay(player)));
			if (objective != null && !hearts) {
				ReadOnlyScoreInfo info = scoreboard.getPlayerScoreInfo(ScoreHolder.fromGameProfile(player.getProfile()), objective);
				if (info != null) {
					int width = font.width(info.formatValue(objective.numberFormatOrDefault(StyledFormat.PLAYER_LIST_DEFAULT)));
					scoreWidth = Math.max(scoreWidth, width > 0 ? spacer + width : 0);
				}
			}
		}
		int slots = players.size();
		int rows = slots;
		int columns = 1;
		while (rows > TAB_MAX_ROWS) {
			columns++;
			rows = (slots + columns - 1) / columns;
		}
		boolean heads = minecraft.getConnection() != null && minecraft.getConnection().onlineMode();
		int objectiveWidth = objective == null ? 0 : hearts ? TAB_HEARTS_WIDTH : scoreWidth;
		int slotWidth = Math.min(columns * ((heads ? TAB_HEAD : 0) + nameWidth + objectiveWidth + TAB_SLOT_PADDING), guiWidth - TAB_MARGIN) / columns;
		int lineWidth = slotWidth * columns + (columns - 1) * TAB_COLUMN_GAP;
		int wrap = guiWidth - TAB_MARGIN;
		List<FormattedCharSequence> header = lines(font, accessor.rikka$header(), wrap);
		List<FormattedCharSequence> footer = lines(font, accessor.rikka$footer(), wrap);
		lineWidth = Math.max(lineWidth, widest(font, header));
		lineWidth = Math.max(lineWidth, widest(font, footer));
		int height = header.size() * TAB_LINE + (header.isEmpty() ? 0 : 1) + rows * TAB_LINE + 1 + (footer.isEmpty() ? 0 : 1 + footer.size() * TAB_LINE);
		return GuiRect.ofEdges(guiWidth / 2 - lineWidth / 2 - 1, TAB_TOP, guiWidth / 2 + lineWidth / 2 + 1, TAB_TOP + height);
	}

	static GuiRect title(Font font, int guiWidth, int guiHeight, Component title, @Nullable Component subtitle) {
		int titleWidth = font.width(title);
		float left = TITLE_SCALE * (-titleWidth / 2 - BACKDROP);
		float right = TITLE_SCALE * (titleWidth - titleWidth / 2 + BACKDROP);
		float bottom = TITLE_SCALE * TITLE_BOTTOM;
		if (subtitle != null) {
			int subtitleWidth = font.width(subtitle);
			left = Math.min(left, SUBTITLE_SCALE * (-subtitleWidth / 2 - BACKDROP));
			right = Math.max(right, SUBTITLE_SCALE * (subtitleWidth - subtitleWidth / 2 + BACKDROP));
			bottom = SUBTITLE_SCALE * SUBTITLE_BOTTOM;
		}
		return GuiRect.ofEdges(guiWidth / 2 + left, guiHeight / 2 + TITLE_SCALE * TITLE_TOP, guiWidth / 2 + right, guiHeight / 2 + bottom);
	}

	static GuiRect actionBar(Font font, int guiWidth, int guiHeight, Component message) {
		int width = font.width(message);
		float top = guiHeight - ACTION_BAR_BASELINE + ACTION_BAR_TOP;
		return GuiRect.ofEdges(
			guiWidth / 2 - width / 2 - BACKDROP,
			top,
			guiWidth / 2 - width / 2 + width + BACKDROP,
			guiHeight - ACTION_BAR_BASELINE + ACTION_BAR_BOTTOM
		);
	}

	static GuiRect chat(Options options, int guiHeight) {
		float scale = options.chatScale().get().floatValue();
		int entryHeight = (int) (9.0 * (options.chatLineSpacing().get() + 1.0));
		int lines = ChatComponent.getHeight(options.chatHeightFocused().get()) / entryHeight;
		int maxWidth = Mth.ceil(ChatComponent.getWidth(options.chatWidth().get()) / scale);
		float bottom = Mth.floor((guiHeight - CHAT_BOTTOM_MARGIN) / scale) * scale;
		float height = lines * entryHeight * scale;
		return new GuiRect(0.0F, bottom - height, (maxWidth + CHAT_PADDING) * scale, height);
	}

	static GuiRect hotbar(Minecraft minecraft, int guiWidth, int guiHeight) {
		boolean survival = minecraft.gameMode != null && minecraft.gameMode.canHurtPlayer();
		float top = guiHeight - (survival ? HOTBAR_SURVIVAL_TOP : HOTBAR_TOP);
		return new GuiRect(guiWidth / 2 - HOTBAR_HALF_WIDTH, top, 2 * HOTBAR_HALF_WIDTH, guiHeight - top);
	}

	static GuiRect toasts(int guiWidth, int width, int slots) {
		return new GuiRect(guiWidth - width, 0.0F, width, slots * Toast.SLOT_HEIGHT);
	}

	private static List<FormattedCharSequence> lines(Font font, @Nullable Component text, int width) {
		return text == null ? List.of() : font.split(text, width);
	}

	private static int widest(Font font, List<FormattedCharSequence> lines) {
		int widest = 0;
		for (FormattedCharSequence line : lines) {
			widest = Math.max(widest, font.width(line));
		}
		return widest;
	}
}
