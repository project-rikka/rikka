package sh.rikka.client.mods.chat;

import net.minecraft.client.Minecraft;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ColorSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.core.setting.StringListSetting;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.mixin.chat.ChatComponentAccessor;

public final class ChatMod extends Mod {
	private static final int DEFAULT_TIMESTAMP_RGB = 0xFF9A9A9A;
	private static final int DEFAULT_STACK_RGB = 0xFFAAAAAA;
	private static final int DEFAULT_MENTION_RGB = 0xFFFFAA00;
	private static volatile @Nullable ChatMod active;

	private boolean stale;

	final BoolSetting smooth = bool("smooth", true);
	final DoubleSetting animationSpeed = number("animation_speed", 1.0, 0.25, 3.0).step(0.25).visibleWhen(this.smooth::get);
	final EnumSetting<ChatHistory> history = choice("history", ChatHistory.LONG);
	final BoolSetting keepHistory = bool("keep_history", true);
	final IntSetting sentHistory = integer("sent_history", 500, 100, 5000).step(100);
	final BoolSetting keepOpen = bool("keep_open", true);
	final IntSetting raise = integer("raise", 0, 0, 60);
	final DoubleSetting backgroundOpacity = number("background_opacity", 0.5, 0.0, 1.0).step(0.05);
	final BoolSetting textShadow = bool("text_shadow", true);
	final BoolSetting indicators = bool("indicators", true);
	final BoolSetting heads = bool("heads", true);
	final BoolSetting timestamps = bool("timestamps", false);
	final EnumSetting<TimeFormat> timestampFormat = choice("timestamp_format", TimeFormat.HOUR_24).visibleWhen(this.timestamps::get);
	final BoolSetting timestampSeconds = bool("timestamp_seconds", false).visibleWhen(this.timestamps::get);
	final ColorSetting timestampColor = color("timestamp_color", DEFAULT_TIMESTAMP_RGB).opaque().visibleWhen(this.timestamps::get);
	final BoolSetting stacking = bool("stacking", true);
	final IntSetting stackRange = integer("stack_range", 5, 1, 30).visibleWhen(this.stacking::get);
	final ColorSetting stackColor = color("stack_color", DEFAULT_STACK_RGB).opaque().visibleWhen(this.stacking::get);
	final BoolSetting mentions = bool("mentions", true);
	final StringListSetting mentionWords = textList("mention_words").visibleWhen(this.mentions::get);
	final ColorSetting mentionColor = color("mention_color", DEFAULT_MENTION_RGB).opaque().visibleWhen(this.mentions::get);
	final BoolSetting mentionBold = bool("mention_bold", true).visibleWhen(this.mentions::get);
	final BoolSetting mentionBackground = bool("mention_background", true).visibleWhen(this.mentions::get);
	final EnumSetting<MentionSound> mentionSound = choice("mention_sound", MentionSound.PLING).visibleWhen(this.mentions::get);
	final BoolSetting copy = bool("copy", true);
	final BoolSetting hideBlank = bool("hide_blank", false);
	final StringListSetting filters = textList("filters");

	final MessageLog log = new MessageLog();
	final ChatLayout layout = new ChatLayout(this);
	final ChatMotion motion = new ChatMotion(this);
	final ChatRenderer renderer = new ChatRenderer(this);
	final ChatIntake intake = new ChatIntake(this);
	final ChatCopy copying = new ChatCopy(this);
	final ChatSenders senders = new ChatSenders();
	final Mentions mentionMatcher = new Mentions(this);

	public ChatMod() {
		super("chat", Category.UTILITY, "forum");
		this.timestamps.onChange(enabled -> relayout());
		this.timestampFormat.onChange(format -> relayout());
		this.timestampSeconds.onChange(seconds -> relayout());
		this.timestampColor.onChange(color -> relayout());
		this.heads.onChange(enabled -> relayout());
		this.textShadow.onChange(enabled -> relayout());
		this.stacking.onChange(enabled -> relayout());
		this.stackColor.onChange(color -> relayout());
		this.mentions.onChange(enabled -> relayout());
		this.mentionWords.onChange(words -> relayout());
		this.mentionColor.onChange(color -> relayout());
		this.mentionBold.onChange(bold -> relayout());
	}

	static @Nullable ChatMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
		relayout();
	}

	@Override
	protected void onDisable() {
		active = null;
		this.motion.clear();
		this.intake.finished();
		this.layout.invalidate();
		refreshLines();
	}

	@EventHandler
	private void onTick(TickEvent.Pre event) {
		if (this.stale) {
			refreshLines();
		}
	}

	private void relayout() {
		this.layout.invalidate();
		this.stale = true;
	}

	private void refreshLines() {
		Minecraft minecraft = Minecraft.getInstance();
		if (minecraft.gui != null) {
			this.stale = false;
			((ChatComponentAccessor) minecraft.gui.hud.getChat()).rikka$refreshTrimmedMessages();
		}
	}
}
