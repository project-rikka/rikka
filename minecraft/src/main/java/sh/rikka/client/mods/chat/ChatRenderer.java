package sh.rikka.client.mods.chat;

import java.util.List;
import java.util.Optional;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.ComponentRenderUtils;
import net.minecraft.client.gui.components.PlayerFaceExtractor;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.multiplayer.chat.GuiMessageTag;
import net.minecraft.network.chat.ClickEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentUtils;
import net.minecraft.network.chat.HoverEvent;
import net.minecraft.network.chat.Style;
import net.minecraft.util.ARGB;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import org.joml.Matrix3x2f;
import org.joml.Vector2f;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.mixin.chat.ChatComponentAccessor;

final class ChatRenderer {
	private static final int BOTTOM_MARGIN = 40;
	private static final int LINE_HEIGHT = 9;
	private static final int ENTRY_LEFT = -4;
	private static final int ENTRY_RIGHT_PADDING = 8;
	private static final float VISIBLE = 1.0E-5F;
	private static final float MENTION_TINT = 0.3F;
	private static final float HOVER_TINT = 0.16F;
	private static final float FLASH_TINT = 0.5F;
	private static final long FLASH_NANOS = 450_000_000L;
	private static final int HOVER_RGB = 0xFFFFFF;
	private static final int FLASH_RGB = 0x55FF55;
	private static final int SCROLL_UNREAD_RGB = 13382451;
	private static final int SCROLL_READ_RGB = 3355562;
	private static final int SCROLL_TRACK_RGB = 13421772;

	private final ChatMod mod;
	private @Nullable GuiGraphicsExtractor graphics;
	private int mouseX;
	private int mouseY;
	private @Nullable GuiMessage hovered;
	private @Nullable Flash flash;
	private float[] alphas = new float[64];

	ChatRenderer(ChatMod mod) {
		this.mod = mod;
	}

	private record Flash(GuiMessage message, long startedAt) {
	}

	void begin(GuiGraphicsExtractor graphics, int mouseX, int mouseY) {
		this.graphics = graphics;
		this.mouseX = mouseX;
		this.mouseY = mouseY;
	}

	void end() {
		this.graphics = null;
	}

	@Nullable GuiMessage hovered() {
		return this.hovered;
	}

	void flash(GuiMessage message) {
		this.flash = new Flash(message, Util.getNanos());
	}

	void render(ChatComponent chat, ChatComponent.ChatGraphicsAccess access, int screenHeight, int ticks, ChatComponent.DisplayMode mode) {
		Minecraft minecraft = Minecraft.getInstance();
		Options options = minecraft.options;
		Font font = minecraft.font;
		ChatComponentAccessor view = (ChatComponentAccessor) chat;
		List<GuiMessage.Line> lines = view.rikka$trimmedMessages();
		int total = lines.size();
		boolean foreground = mode.foreground;
		boolean restricted = mode.showRestrictedPrompt;
		if (this.graphics != null) {
			this.hovered = null;
		}
		if (total == 0 && !restricted) {
			return;
		}
		ChatMotion motion = this.mod.motion;
		ChatLayout layout = this.mod.layout;
		MessageLog log = this.mod.log;
		float scale = (float) options.chatScale().get().doubleValue();
		int maxWidth = Mth.ceil(ChatComponent.getWidth(options.chatWidth().get()) / scale);
		int chatBottom = Mth.floor((screenHeight - BOTTOM_MARGIN - this.mod.raise.get()) / scale);
		float textOpacity = options.chatOpacity().get().floatValue() * 0.9F + 0.1F;
		float backgroundOpacity = this.mod.backgroundOpacity.getFloat();
		double spacing = options.chatLineSpacing().get();
		int entryHeight = (int) (LINE_HEIGHT * (spacing + 1.0));
		int entryBottomToMessageY = (int) Math.round(8.0 * (spacing + 1.0) - 4.0 * spacing);
		long queueSize = minecraft.gui.chatListener().queueSize();
		float focus = motion.focus(foreground);
		float time = ticks + (motion.enabled() ? minecraft.getDeltaTracker().getGameTimeDeltaPartialTick(false) : 0.0F);
		int position = view.rikka$chatScrollbarPos();
		float visual = motion.scroll(position);
		int focusedRows = ChatComponent.getHeight(options.chatHeightFocused().get()) / entryHeight;
		int unfocusedRows = ChatComponent.getHeight(options.chatHeightUnfocused().get()) / entryHeight;
		float rows = Mth.lerp(focus, unfocusedRows, focusedRows);
		int base = Mth.floor(visual);
		float shift = (visual - base) * entryHeight;
		int first = Math.max(0, base);
		int last = Math.min(total, Mth.ceil(visual + rows));
		if (this.alphas.length < last - first) {
			this.alphas = new float[Math.max(last - first, this.alphas.length * 2)];
		}
		int count = 0;
		for (int index = first; index < last; index++) {
			float rowOffset = index - visual;
			float edge = Math.min(Mth.clamp(rowOffset + 1.0F, 0.0F, 1.0F), Mth.clamp(rows - rowOffset, 0.0F, 1.0F));
			GuiMessage.Line line = lines.get(index);
			float alpha = Math.max(timeAlpha(line.addedTime(), time), focus) * edge * motion.arrival(line.parent());
			this.alphas[index - first] = alpha;
			if (alpha > VISIBLE) {
				count++;
			}
		}

		Cursor cursor = new Cursor(access);
		access.updatePose(pose -> {
			pose.scale(scale, scale);
			pose.translate(4.0F, 0.0F);
		});
		GuiGraphicsExtractor target = this.graphics;
		if (foreground && target != null) {
			this.hovered = hoveredMessage(target, lines, first, last, base, chatBottom, entryHeight, shift, maxWidth);
		}
		Flash current = this.flash;
		float flashAlpha = current == null ? 0.0F : 1.0F - Math.min(1.0F, (Util.getNanos() - current.startedAt) / (float) FLASH_NANOS);
		boolean hoverTint = foreground && minecraft.hasControlDown();
		int mentionRgb = this.mod.mentionColor.argb() & 0xFFFFFF;

		cursor.to(0.0F, shift);
		for (int index = first; index < last; index++) {
			float alpha = this.alphas[index - first];
			if (alpha <= VISIBLE) {
				continue;
			}
			GuiMessage.Line line = lines.get(index);
			GuiMessage parent = line.parent();
			int entryBottom = chatBottom - (index - base) * entryHeight;
			int entryTop = entryBottom - entryHeight;
			int right = maxWidth + ENTRY_RIGHT_PADDING;
			access.fill(ENTRY_LEFT, entryTop, right, entryBottom, ARGB.black(alpha * backgroundOpacity));
			MessageDetails details = log.of(parent);
			if (details != null && details.mentioned() && this.mod.mentionBackground.get()) {
				tint(access, ENTRY_LEFT, entryTop, right, entryBottom, mentionRgb, alpha * MENTION_TINT);
			}
			if (hoverTint && parent == this.hovered && this.mod.copy.get()) {
				tint(access, ENTRY_LEFT, entryTop, right, entryBottom, HOVER_RGB, alpha * HOVER_TINT);
			}
			if (current != null && parent == current.message) {
				tint(access, ENTRY_LEFT, entryTop, right, entryBottom, FLASH_RGB, alpha * flashAlpha * FLASH_TINT);
			}
		}
		cursor.to(0.0F, 0.0F);
		if (queueSize > 0L) {
			access.fill(-2, chatBottom, maxWidth + 4, chatBottom + LINE_HEIGHT, ARGB.black(backgroundOpacity));
		}
		int lineAboveMessagesY = chatBottom - (count + 1) * entryHeight;
		if (restricted) {
			access.fill(-2, lineAboveMessagesY, maxWidth + 4 + 4, lineAboveMessagesY + entryHeight, ARGB.black(backgroundOpacity));
		}

		cursor.to(0.0F, shift);
		boolean hoveredOverMessage = false;
		for (int index = last - 1; index >= first; index--) {
			float alpha = this.alphas[index - first];
			if (alpha <= VISIBLE) {
				continue;
			}
			GuiMessage.Line line = lines.get(index);
			GuiMessage parent = line.parent();
			MessageDetails details = log.of(parent);
			ChatLayout.Slots slots = layout.slots(details);
			int entryBottom = chatBottom - (index - base) * entryHeight;
			int entryTop = entryBottom - entryHeight;
			int textTop = entryBottom - entryBottomToMessageY;
			float opacity = alpha * textOpacity;
			boolean startsMessage = index + 1 >= total || lines.get(index + 1).parent() != parent;
			if (startsMessage && slots.stamp() != null) {
				cursor.to(0.0F, shift);
				access.handleMessage(textTop, opacity, slots.stamp());
			}
			if (startsMessage && slots.head() && target != null && details != null) {
				PlayerInfo sender = details.sender();
				if (sender != null) {
					cursor.to(slots.headX(), shift);
					PlayerFaceExtractor.extractRenderState(target, sender.getSkin(), 0, textTop, ChatLayout.HEAD_SIZE, ARGB.white(opacity));
				}
			}
			cursor.to(slots.textX(), shift);
			hoveredOverMessage |= access.handleMessage(textTop, opacity, line.content());
			boolean forceIcon = false;
			if (line.endOfEntry()) {
				forceIcon = hoveredOverMessage;
				hoveredOverMessage = false;
			}
			GuiMessageTag tag = line.tag();
			if (tag != null && this.mod.indicators.get()) {
				cursor.to(0.0F, shift);
				access.handleTag(ENTRY_LEFT, entryTop, -2, entryBottom, opacity, tag);
				if (tag.icon() != null) {
					int iconLeft = line.getTagIconLeft(font) + slots.textX();
					access.handleTagIcon(iconLeft, textTop + LINE_HEIGHT, forceIcon, tag, tag.icon());
				}
			}
		}
		cursor.to(0.0F, 0.0F);

		if (queueSize > 0L) {
			Component queueMessage = Component.translatable("chat.queue", queueSize).setStyle(Prompts.QUEUE_STYLE);
			access.handleMessage(chatBottom + LINE_HEIGHT - 8, 0.5F * textOpacity, queueMessage.getVisualOrderText());
		}
		if (restricted) {
			FormattedCharSequence message = font.width(Prompts.RESTRICTED) > maxWidth
				? ComponentRenderUtils.clipText(Prompts.RESTRICTED_HOVER, font, maxWidth)
				: Prompts.RESTRICTED.getVisualOrderText();
			access.handleMessage(lineAboveMessagesY + entryHeight - entryBottomToMessageY - 1, textOpacity, message);
		}
		if (total > 0 && foreground) {
			scrollbar(access, view, position, total, count, entryHeight, chatBottom, maxWidth);
		}
	}

	private static void scrollbar(
		ChatComponent.ChatGraphicsAccess access, ChatComponentAccessor view, int position, int total, int count, int entryHeight,
		int chatBottom, int maxWidth
	) {
		int chatHeight = count * entryHeight;
		int virtualHeight = total * entryHeight;
		if (virtualHeight == chatHeight) {
			return;
		}
		int y = position * chatHeight / total - chatBottom;
		int height = chatHeight * chatHeight / virtualHeight;
		int alpha = y > 0 ? 170 : 96;
		int color = view.rikka$newMessageSinceScroll() ? SCROLL_UNREAD_RGB : SCROLL_READ_RGB;
		int left = maxWidth + 4;
		access.fill(left, -y, left + 2, -y - height, ARGB.color(alpha, color));
		access.fill(left + 2, -y, left + 1, -y - height, ARGB.color(alpha, SCROLL_TRACK_RGB));
	}

	private @Nullable GuiMessage hoveredMessage(
		GuiGraphicsExtractor target, List<GuiMessage.Line> lines, int first, int last, int base, int chatBottom, int entryHeight, float shift,
		int maxWidth
	) {
		Vector2f local = target.pose().invert(new Matrix3x2f()).transformPosition(this.mouseX, this.mouseY, new Vector2f());
		if (local.x < ENTRY_LEFT || local.x >= maxWidth + ENTRY_RIGHT_PADDING) {
			return null;
		}
		for (int index = first; index < last; index++) {
			if (this.alphas[index - first] <= VISIBLE) {
				continue;
			}
			float bottom = chatBottom - (index - base) * entryHeight + shift;
			if (local.y >= bottom - entryHeight && local.y < bottom) {
				return lines.get(index).parent();
			}
		}
		return null;
	}

	private static void tint(ChatComponent.ChatGraphicsAccess access, int left, int top, int right, int bottom, int rgb, float alpha) {
		if (alpha > VISIBLE) {
			access.fill(left, top, right, bottom, ARGB.color(alpha, rgb));
		}
	}

	private static float timeAlpha(int addedTime, float time) {
		double fade = Mth.clamp((1.0 - (time - addedTime) / 200.0) * 10.0, 0.0, 1.0);
		return (float) (fade * fade);
	}

	private static final class Prompts {
		private static final Style QUEUE_STYLE = Style.EMPTY
			.withClickEvent(new ClickEvent.Custom(ChatComponent.QUEUE_EXPAND_ID, Optional.empty()))
			.withHoverEvent(new HoverEvent.ShowText(Component.translatable("chat.queue.tooltip")));
		private static final Component RESTRICTED = Component.translatable("chat_screen.restricted")
			.withStyle(Style.EMPTY
				.withColor(ChatFormatting.RED)
				.withUnderlined(true)
				.withClickEvent(new ClickEvent.Custom(ChatComponent.GO_TO_RESTRICTIONS_SCREEN, Optional.empty())));
		private static final Component RESTRICTED_HOVER = ComponentUtils.mergeStyles(
			RESTRICTED, Style.EMPTY.withHoverEvent(new HoverEvent.ShowText(Component.translatable("chat_screen.restricted")))
		);

		private Prompts() {
		}
	}

	private static final class Cursor {
		private final ChatComponent.ChatGraphicsAccess access;
		private float x;
		private float y;

		private Cursor(ChatComponent.ChatGraphicsAccess access) {
			this.access = access;
		}

		private void to(float x, float y) {
			float dx = x - this.x;
			float dy = y - this.y;
			if (dx != 0.0F || dy != 0.0F) {
				this.access.updatePose(pose -> pose.translate(dx, dy));
				this.x = x;
				this.y = y;
			}
		}
	}
}
