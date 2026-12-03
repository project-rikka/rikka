package sh.rikka.client.mods.visual;

import java.util.EnumSet;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.alchemy.PotionContents;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetSetting;

public final class ShinyPotsMod extends Mod {
	private static volatile @Nullable ShinyPotsMod active;

	private final EnumSetSetting<PotionKind> kinds = choices("kinds", EnumSet.of(PotionKind.DRINKABLE, PotionKind.SPLASH, PotionKind.LINGERING));
	private final BoolSetting plain = bool("plain", false);

	public ShinyPotsMod() {
		super("shiny_pots", Category.VISUAL, "experiment");
	}

	static @Nullable ShinyPotsMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
	}

	boolean glints(ItemStack stack) {
		PotionKind kind = PotionKind.of(stack);
		if (kind == null || !this.kinds.contains(kind) || stack.has(DataComponents.ENCHANTMENT_GLINT_OVERRIDE)) {
			return false;
		}
		return this.plain.get() || stack.getOrDefault(DataComponents.POTION_CONTENTS, PotionContents.EMPTY).hasEffects();
	}
}
