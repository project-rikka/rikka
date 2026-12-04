package sh.rikka.client.mods.autotext;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.Set;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.StringUtil;
import net.minecraft.util.Util;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.CancellableEvent;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.KeyModifier;
import sh.rikka.client.core.setting.TextBinding;
import sh.rikka.client.core.setting.TextBindingListSetting;
import sh.rikka.client.game.event.InputAction;
import sh.rikka.client.game.event.KeyInputEvent;
import sh.rikka.client.game.event.MouseInputEvent;

public final class AutoTextMod extends Mod {
	private static final Pattern WHITESPACE = Pattern.compile("\\s+");
	private static final double NANOS_PER_SECOND = 1.0E9;

	private final TextBindingListSetting entries = textBindings("entries");
	private final DoubleSetting cooldown = number("cooldown", 1.0, 0.0, 10.0).step(0.1);
	private final BoolSetting placeholders = bool("placeholders", true);
	private long lastSentAt;
	private boolean hasSent;

	public AutoTextMod() {
		super("auto_text", Category.UTILITY, "quick_phrases");
	}

	@EventHandler
	private void onKeyInput(KeyInputEvent event) {
		handle(event, event.key(), event.action());
	}

	@EventHandler
	private void onMouseInput(MouseInputEvent event) {
		handle(event, event.key(), event.action());
	}

	private void handle(CancellableEvent event, InputConstants.Key key, InputAction action) {
		if (action != InputAction.PRESS) {
			return;
		}
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		ClientPacketListener connection = minecraft.getConnection();
		if (player == null || connection == null || minecraft.gui.screen() != null) {
			return;
		}
		TextBinding binding = bound(key, KeyModifier.held());
		if (binding == null) {
			return;
		}
		event.cancel();
		if (!cooledDown()) {
			return;
		}
		String text = this.placeholders.get() ? Placeholders.resolve(binding.text(), minecraft, player) : binding.text();
		String message = StringUtil.trimChatMessage(WHITESPACE.matcher(text.strip()).replaceAll(" "));
		if (message.isEmpty() || message.equals("/")) {
			return;
		}
		this.lastSentAt = Util.getNanos();
		this.hasSent = true;
		if (message.startsWith("/")) {
			connection.sendCommand(message.substring(1));
		} else {
			connection.sendChat(message);
		}
	}

	private @Nullable TextBinding bound(InputConstants.Key key, Set<KeyModifier> held) {
		TextBinding best = null;
		for (TextBinding binding : this.entries.get()) {
			if (!binding.text().isBlank() && binding.matches(key, held) && (best == null || binding.modifiers().size() > best.modifiers().size())) {
				best = binding;
			}
		}
		return best;
	}

	private boolean cooledDown() {
		return !this.hasSent || (Util.getNanos() - this.lastSentAt) >= this.cooldown.get() * NANOS_PER_SECOND;
	}
}
