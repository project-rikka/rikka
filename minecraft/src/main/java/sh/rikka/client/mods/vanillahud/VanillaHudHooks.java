package sh.rikka.client.mods.vanillahud;

import java.util.Collection;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.ActiveTextCollector;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.client.gui.components.BossHealthOverlay;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.LerpingBossEvent;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.gui.components.toasts.SystemToast;
import net.minecraft.client.gui.components.toasts.Toast;
import net.minecraft.client.gui.components.toasts.ToastManager;
import net.minecraft.network.chat.Component;
import net.minecraft.util.Mth;
import net.minecraft.world.scores.DisplaySlot;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.Scoreboard;
import org.joml.Matrix3x2f;
import org.joml.Matrix3x2fStack;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.mod.HudEditing;
import sh.rikka.client.core.mod.HudKind;
import sh.rikka.client.mixin.vanillahud.BossHealthOverlayAccessor;
import sh.rikka.client.mixin.vanillahud.HudAccessor;
import sh.rikka.client.mixin.vanillahud.ToastInstanceAccessor;
import sh.rikka.client.mixin.vanillahud.ToastManagerAccessor;

public final class VanillaHudHooks {
	private static final int PREVIEW_TITLE_FADE_IN = 10;
	private static final int PREVIEW_TITLE_STAY = 70;
	private static final int PREVIEW_TITLE_FADE_OUT = 20;
	private static final int PREVIEW_TITLE_TIME = 50;
	private static final int PREVIEW_OVERLAY_TIME = 100;

	private VanillaHudHooks() {
	}

	public static void bossBar(Hud hud, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		Minecraft minecraft = Minecraft.getInstance();
		VanillaElement element = vanilla.element(VanillaElementKind.BOSS_BAR);
		Collection<LerpingBossEvent> events = events(hud.getBossOverlay());
		if (!events.isEmpty()) {
			element.draw(graphics, () -> VanillaLayouts.bossBar(minecraft.font, graphics.guiWidth(), graphics.guiHeight(), events), original);
		} else if (previewing()) {
			BossHealthOverlay preview = VanillaPreview.bossOverlay();
			element.draw(
				graphics,
				() -> VanillaLayouts.bossBar(minecraft.font, graphics.guiWidth(), graphics.guiHeight(), events(preview)),
				() -> preview.extractRenderState(graphics)
			);
		}
	}

	public static void scoreboardSidebar(Hud hud, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		VanillaElement element = vanilla.element(VanillaElementKind.SCOREBOARD);
		element.clearDrawn();
		original.run();
		if (!element.wasDrawn() && previewing()) {
			graphics.nextStratum();
			((HudAccessor) hud).rikka$displayScoreboardSidebar(graphics, VanillaPreview.scoreboard());
		}
	}

	public static void scoreboard(GuiGraphicsExtractor graphics, Objective objective, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		vanilla.element(VanillaElementKind.SCOREBOARD).draw(
			graphics,
			() -> VanillaLayouts.scoreboard(Minecraft.getInstance().font, objective, graphics.guiWidth(), graphics.guiHeight()),
			original
		);
	}

	public static void tabListFrame(Hud hud, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		VanillaElement element = vanilla.element(VanillaElementKind.TAB_LIST);
		element.clearDrawn();
		original.run();
		Minecraft minecraft = Minecraft.getInstance();
		if (!element.wasDrawn() && previewing() && minecraft.level != null && minecraft.getConnection() != null) {
			Scoreboard scoreboard = minecraft.level.getScoreboard();
			graphics.nextStratum();
			hud.getTabList().extractRenderState(graphics, graphics.guiWidth(), scoreboard, scoreboard.getDisplayObjective(DisplaySlot.LIST));
		}
	}

	public static void tabList(
		PlayerTabOverlay overlay, GuiGraphicsExtractor graphics, Scoreboard scoreboard, @Nullable Objective objective, Runnable original
	) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		vanilla.element(VanillaElementKind.TAB_LIST).draw(
			graphics,
			() -> VanillaLayouts.tabList(Minecraft.getInstance(), overlay, graphics.guiWidth(), scoreboard, objective),
			original
		);
	}

	public static void title(Hud hud, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		VanillaElement element = vanilla.element(VanillaElementKind.TITLE);
		HudAccessor state = (HudAccessor) hud;
		Component title = state.rikka$title();
		if (title != null && state.rikka$titleTime() > 0) {
			Component subtitle = state.rikka$subtitle();
			element.draw(graphics, () -> titleLayout(graphics, title, subtitle), original);
		} else if (previewing()) {
			TitleSnapshot saved = TitleSnapshot.of(state);
			Component sampleTitle = VanillaPreview.title();
			Component sampleSubtitle = VanillaPreview.subtitle();
			TitleSnapshot.preview(state, sampleTitle, sampleSubtitle);
			try {
				element.draw(graphics, () -> titleLayout(graphics, sampleTitle, sampleSubtitle), original);
			} finally {
				saved.restore(state);
			}
		}
	}

	public static void actionBar(Hud hud, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		VanillaElement element = vanilla.element(VanillaElementKind.ACTION_BAR);
		HudAccessor state = (HudAccessor) hud;
		Component message = state.rikka$overlayMessage();
		if (message != null && state.rikka$overlayMessageTime() > 0) {
			element.draw(graphics, () -> actionBarLayout(graphics, message), original);
		} else if (previewing()) {
			OverlaySnapshot saved = OverlaySnapshot.of(state);
			Component sample = VanillaPreview.actionBar();
			OverlaySnapshot.preview(state, sample);
			try {
				element.draw(graphics, () -> actionBarLayout(graphics, sample), original);
			} finally {
				saved.restore(state);
			}
		}
	}

	public static void hotbar(GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		vanilla.element(VanillaElementKind.HOTBAR).draw(
			graphics,
			() -> VanillaLayouts.hotbar(Minecraft.getInstance(), graphics.guiWidth(), graphics.guiHeight()),
			original
		);
	}

	public static void chat(
		GuiGraphicsExtractor graphics, ChatComponent chat, ChatComponent.DisplayMode mode, Consumer<ChatComponent.DisplayMode> original
	) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		VanillaElement element = vanilla.element(VanillaElementKind.CHAT);
		Supplier<GuiRect> natural = () -> VanillaLayouts.chat(Minecraft.getInstance().options, graphics.guiHeight());
		if (mode.foreground) {
			element.place(graphics, natural, () -> original.accept(mode));
		} else if (previewing()) {
			element.place(graphics, natural, () -> VanillaPreview.chat(chat, () -> original.accept(ChatComponent.DisplayMode.FOREGROUND)));
		} else {
			element.draw(graphics, natural, () -> original.accept(mode));
		}
	}

	public static void chatClicks(ActiveTextCollector collector, Runnable original) {
		GuiTransform transform = chatTransform();
		if (transform == null) {
			original.run();
			return;
		}
		ActiveTextCollector.Parameters defaults = collector.defaultParameters();
		Matrix3x2f pose = new Matrix3x2f(defaults.pose());
		transform.apply(pose);
		collector.defaultParameters(defaults.withPose(pose));
		try {
			original.run();
		} finally {
			collector.defaultParameters(defaults);
		}
	}

	public static void toasts(ToastManager manager, GuiGraphicsExtractor graphics, Runnable original) {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		int width = Toast.DEFAULT_WIDTH;
		int slots = 1;
		List<?> visible = ((ToastManagerAccessor) manager).rikka$visibleToasts();
		for (Object instance : visible) {
			ToastInstanceAccessor toast = (ToastInstanceAccessor) instance;
			width = Math.max(width, toast.rikka$toast().width());
			slots = Math.max(slots, toast.rikka$firstSlotIndex() + toast.rikka$occupiedSlotCount());
		}
		VanillaElement element = vanilla.element(VanillaElementKind.TOASTS);
		if (!visible.isEmpty() || !previewing()) {
			int shownWidth = width;
			int shownSlots = slots;
			element.draw(graphics, () -> VanillaLayouts.toasts(graphics.guiWidth(), shownWidth, shownSlots), original);
			return;
		}
		SystemToast sample = VanillaPreview.toast();
		int sampleWidth = Math.max(width, sample.width());
		element.draw(graphics, () -> VanillaLayouts.toasts(
			graphics.guiWidth(),
			sampleWidth,
			Mth.positiveCeilDiv(sample.height(), Toast.SLOT_HEIGHT)
		), () -> {
			original.run();
			drawSample(graphics, sample);
		});
	}

	private static void drawSample(GuiGraphicsExtractor graphics, SystemToast sample) {
		Matrix3x2fStack pose = graphics.pose();
		pose.pushMatrix();
		try {
			pose.translate(graphics.guiWidth() - sample.width(), 0.0F);
			sample.extractRenderState(graphics, Minecraft.getInstance().font, 0L);
		} finally {
			pose.popMatrix();
		}
	}

	private static boolean previewing() {
		return HudEditing.isEditing(HudKind.VANILLA);
	}

	private static @Nullable GuiTransform chatTransform() {
		VanillaHud vanilla = RikkaClient.vanillaHud();
		Minecraft minecraft = Minecraft.getInstance();
		return vanilla.element(VanillaElementKind.CHAT).transform(minecraft.getWindow().getGuiScaledWidth(), minecraft.getWindow().getGuiScaledHeight());
	}

	private static Collection<LerpingBossEvent> events(BossHealthOverlay overlay) {
		return ((BossHealthOverlayAccessor) overlay).rikka$events().values();
	}

	private static GuiRect titleLayout(GuiGraphicsExtractor graphics, Component title, @Nullable Component subtitle) {
		return VanillaLayouts.title(Minecraft.getInstance().font, graphics.guiWidth(), graphics.guiHeight(), title, subtitle);
	}

	private static GuiRect actionBarLayout(GuiGraphicsExtractor graphics, Component message) {
		return VanillaLayouts.actionBar(Minecraft.getInstance().font, graphics.guiWidth(), graphics.guiHeight(), message);
	}

	private record TitleSnapshot(
		@Nullable Component title, @Nullable Component subtitle, int time, int fadeIn, int stay, int fadeOut
	) {
		static TitleSnapshot of(HudAccessor state) {
			return new TitleSnapshot(
				state.rikka$title(),
				state.rikka$subtitle(),
				state.rikka$titleTime(),
				state.rikka$titleFadeInTime(),
				state.rikka$titleStayTime(),
				state.rikka$titleFadeOutTime()
			);
		}

		static void preview(HudAccessor state, Component title, Component subtitle) {
			state.rikka$setTitle(title);
			state.rikka$setSubtitle(subtitle);
			state.rikka$setTitleTime(PREVIEW_TITLE_TIME);
			state.rikka$setTitleFadeInTime(PREVIEW_TITLE_FADE_IN);
			state.rikka$setTitleStayTime(PREVIEW_TITLE_STAY);
			state.rikka$setTitleFadeOutTime(PREVIEW_TITLE_FADE_OUT);
		}

		void restore(HudAccessor state) {
			state.rikka$setTitle(this.title);
			state.rikka$setSubtitle(this.subtitle);
			state.rikka$setTitleTime(this.time);
			state.rikka$setTitleFadeInTime(this.fadeIn);
			state.rikka$setTitleStayTime(this.stay);
			state.rikka$setTitleFadeOutTime(this.fadeOut);
		}
	}

	private record OverlaySnapshot(@Nullable Component message, int time, boolean animated) {
		static OverlaySnapshot of(HudAccessor state) {
			return new OverlaySnapshot(state.rikka$overlayMessage(), state.rikka$overlayMessageTime(), state.rikka$overlayMessageAnimated());
		}

		static void preview(HudAccessor state, Component message) {
			state.rikka$setOverlayMessage(message);
			state.rikka$setOverlayMessageTime(PREVIEW_OVERLAY_TIME);
			state.rikka$setOverlayMessageAnimated(false);
		}

		void restore(HudAccessor state) {
			state.rikka$setOverlayMessage(this.message);
			state.rikka$setOverlayMessageTime(this.time);
			state.rikka$setOverlayMessageAnimated(this.animated);
		}
	}
}
