package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.ReadOnlyScoreInfo;
import net.minecraft.world.scores.ScoreHolder;
import net.minecraft.world.scores.Scoreboard;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyTabList;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(PlayerTabOverlay.class)
abstract class PlayerTabOverlayMixin {
	private static final int BACKGROUND = Integer.MIN_VALUE;
	private static final int SLOT_BACKGROUND = 553648127;
	private static final int WHITE = -1;

	@Shadow
	@Final
	private Minecraft minecraft;

	@Shadow
	public abstract Component getNameForDisplay(PlayerInfo info);

	@Shadow
	protected abstract void extractPingIcon(GuiGraphicsExtractor graphics, int slotWidth, int x, int y, PlayerInfo info);

	@Inject(method = "extractRenderState", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyTabList(
		GuiGraphicsExtractor graphics, int screenWidth, Scoreboard scoreboard, @Nullable Objective objective, CallbackInfo callback
	) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return;
		}

		callback.cancel();
		List<PlayerInfo> players = LegacyTabList.entries(this.minecraft.player.connection.getListedOnlinePlayers());
		int slots = LegacyTabList.maxPlayers();
		LegacyTabList.Layout layout = LegacyTabList.layout(slots, screenWidth);
		int top = LegacyTabList.TOP;
		graphics.fill(
			layout.left() - 1,
			top - 1,
			layout.left() + layout.columnWidth() * layout.columns(),
			top + LegacyTabList.ROW_HEIGHT * layout.rows(),
			BACKGROUND
		);
		for (int slot = 0; slot < slots; slot++) {
			int x = layout.left() + slot % layout.columns() * layout.columnWidth();
			int y = top + slot / layout.columns() * LegacyTabList.ROW_HEIGHT;
			graphics.fill(x, y, x + layout.columnWidth() - 1, y + LegacyTabList.ROW_HEIGHT - 1, SLOT_BACKGROUND);
			if (slot < players.size()) {
				this.rikka$extractPlayer(graphics, scoreboard, objective, players.get(slot), x, y, layout.columnWidth());
			}
		}
	}

	private void rikka$extractPlayer(
		GuiGraphicsExtractor graphics, Scoreboard scoreboard, @Nullable Objective objective, PlayerInfo info, int x, int y, int columnWidth
	) {
		Font font = this.minecraft.font;
		Component name = this.getNameForDisplay(info);
		graphics.text(font, name, x, y, WHITE);
		if (objective != null) {
			int scoreLeft = x + font.width(name) + LegacyTabList.SCORE_GAP;
			int scoreRight = x + columnWidth - LegacyTabList.PING_WIDTH - LegacyTabList.SCORE_GAP;
			if (scoreRight - scoreLeft > LegacyTabList.SCORE_GAP) {
				ReadOnlyScoreInfo score = scoreboard.getPlayerScoreInfo(ScoreHolder.fromGameProfile(info.getProfile()), objective);
				Component text = Component.literal(String.valueOf(score == null ? 0 : score.value())).withStyle(ChatFormatting.YELLOW);
				graphics.text(font, text, scoreRight - font.width(text), y, WHITE);
			}
		}

		this.extractPingIcon(graphics, columnWidth - 1, x, y, info);
	}
}
