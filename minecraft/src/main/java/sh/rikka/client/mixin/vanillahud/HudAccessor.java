package sh.rikka.client.mixin.vanillahud;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.network.chat.Component;
import net.minecraft.world.scores.Objective;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;
import org.spongepowered.asm.mixin.gen.Invoker;

@Mixin(Hud.class)
public interface HudAccessor {
	@Accessor("title")
	@Nullable Component rikka$title();

	@Accessor("title")
	void rikka$setTitle(@Nullable Component title);

	@Accessor("subtitle")
	@Nullable Component rikka$subtitle();

	@Accessor("subtitle")
	void rikka$setSubtitle(@Nullable Component subtitle);

	@Accessor("titleTime")
	int rikka$titleTime();

	@Accessor("titleTime")
	void rikka$setTitleTime(int ticks);

	@Accessor("titleFadeInTime")
	int rikka$titleFadeInTime();

	@Accessor("titleFadeInTime")
	void rikka$setTitleFadeInTime(int ticks);

	@Accessor("titleStayTime")
	int rikka$titleStayTime();

	@Accessor("titleStayTime")
	void rikka$setTitleStayTime(int ticks);

	@Accessor("titleFadeOutTime")
	int rikka$titleFadeOutTime();

	@Accessor("titleFadeOutTime")
	void rikka$setTitleFadeOutTime(int ticks);

	@Accessor("overlayMessageString")
	@Nullable Component rikka$overlayMessage();

	@Accessor("overlayMessageString")
	void rikka$setOverlayMessage(@Nullable Component message);

	@Accessor("overlayMessageTime")
	int rikka$overlayMessageTime();

	@Accessor("overlayMessageTime")
	void rikka$setOverlayMessageTime(int ticks);

	@Accessor("animateOverlayMessageColor")
	boolean rikka$overlayMessageAnimated();

	@Accessor("animateOverlayMessageColor")
	void rikka$setOverlayMessageAnimated(boolean animated);

	@Invoker("displayScoreboardSidebar")
	void rikka$displayScoreboardSidebar(GuiGraphicsExtractor graphics, Objective objective);
}
