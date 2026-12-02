package sh.rikka.client.mixin.serverlist;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.multiplayer.ServerSelectionList;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.ui.serverlist.ServerVersionTag;

@Mixin(ServerSelectionList.OnlineServerEntry.class)
abstract class OnlineServerEntryMixin {
	@Shadow
	@Final
	private ServerData serverData;

	@Shadow
	public abstract int getContentRight();

	@WrapOperation(
		method = "extractContent",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Ljava/lang/String;III)V")
	)
	private void rikka$drawVersion(GuiGraphicsExtractor graphics, Font font, String name, int x, int y, int color, Operation<Void> original) {
		original.call(graphics, font, name, x, y, color);
		ServerVersionTag.draw(graphics, font, this.serverData, x + font.width(name), y, getContentRight());
	}

	@WrapOperation(
		method = "extractContent",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;setTooltipForNextFrame(Lnet/minecraft/network/chat/Component;II)V")
	)
	private void rikka$explainVersion(GuiGraphicsExtractor graphics, Component tooltip, int x, int y, Operation<Void> original) {
		List<Component> lines = ServerVersionTag.tooltip(this.serverData, tooltip);
		if (lines == null) {
			original.call(graphics, tooltip, x, y);
		} else {
			ServerVersionTag.show(graphics, lines, x, y);
		}
	}
}
