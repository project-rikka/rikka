package sh.rikka.client.mods.appleskin;

import java.util.Optional;
import java.util.function.Function;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.ItemStack;

public final class AppleSkinHooks {
	private AppleSkinHooks() {
	}

	public static void foodBegin(GuiGraphicsExtractor graphics, int yLineBase, int xRight) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.foodOverlay().begin(graphics, xRight, yLineBase);
		}
	}

	public static void foodIcon(int x, int y) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.foodOverlay().icon(x, y);
		}
	}

	public static void foodEnd(GuiGraphicsExtractor graphics, Player player) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.foodOverlay().end(graphics, player);
		}
	}

	public static void heartsBegin(float maxHealth) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.healthOverlay().begin(maxHealth);
		}
	}

	public static void heartX(int x) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.healthOverlay().x(x);
		}
	}

	public static void heartY(int y) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.healthOverlay().y(y);
		}
	}

	public static void heartsEnd(GuiGraphicsExtractor graphics, Player player, int currentHealth, float maxHealth) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.healthOverlay().end(graphics, player, currentHealth, maxHealth);
		}
	}

	public static void blockBroken() {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod != null) {
			mod.blockBroken();
		}
	}

	public static Optional<TooltipComponent> tooltipImage(ItemStack stack, Optional<TooltipComponent> vanilla) {
		AppleSkinMod mod = AppleSkinMod.active();
		if (mod == null || vanilla.isPresent() || !mod.tooltip() || mod.tooltipShift() && !Minecraft.getInstance().hasShiftDown()) {
			return vanilla;
		}
		FoodValues food = FoodValues.of(stack);
		return food == null ? vanilla : Optional.of(new FoodTooltip(food));
	}

	public static ClientTooltipComponent tooltipComponent(TooltipComponent component, Function<TooltipComponent, ClientTooltipComponent> vanilla) {
		return component instanceof FoodTooltip food ? new FoodTooltipComponent(food) : vanilla.apply(component);
	}
}
