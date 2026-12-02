package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Options;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.options.MouseSettingsScreen;
import net.minecraft.client.gui.screens.options.OptionsSubScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.fidelity.visual.LegacySensitivity;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MouseSettingsScreen.class)
abstract class MouseSettingsScreenMixin extends OptionsSubScreen {
	private MouseSettingsScreenMixin(Screen lastScreen, Options options, Component title) {
		super(lastScreen, options, title);
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a) {
		super.extractRenderState(graphics, mouseX, mouseY, a);
		if (this.list == null || !ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return;
		}

		AbstractWidget slider = this.list.findOption(this.options.sensitivity());
		if (slider != null && slider.isHovered()) {
			int percent = LegacySensitivity.percent(this.options.sensitivity().get());
			graphics.setTooltipForNextFrame(Component.translatable("rikka.visual.legacy_sensitivity", percent), mouseX, mouseY);
		}
	}
}
