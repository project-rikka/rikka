package sh.rikka.client.mods.counter;

import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.Optional;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.alchemy.PotionContents;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.setting.EnumSetSetting;
import sh.rikka.client.core.setting.RegistrySetSetting;
import sh.rikka.client.core.setting.ScreenPosition;

public final class PotionCounterMod extends CounterHudMod {
	private static final int SAMPLE_HEALING = 12;

	private final RegistrySetSetting<MobEffect> effects = registrySet("effects", BuiltInRegistries.MOB_EFFECT, List.of(MobEffects.INSTANT_HEALTH.value()));
	private final EnumSetSetting<PotionForm> forms = choices("forms", EnumSet.of(PotionForm.SPLASH));

	public PotionCounterMod(ScreenPosition defaultPosition) {
		super("potion_counter", defaultPosition, "science");
	}

	@Override
	protected List<CounterRow> rows(List<ItemStack> stacks) {
		List<CounterRow> rows = new ArrayList<>();
		for (Identifier id : this.effects.get()) {
			MobEffect effect = BuiltInRegistries.MOB_EFFECT.getOptional(id).orElse(null);
			if (effect == null) {
				continue;
			}
			int count = 0;
			@Nullable ItemStack shown = null;
			for (ItemStack stack : stacks) {
				if (isSelectedForm(stack) && carries(stack, effect)) {
					count += stack.getCount();
					if (shown == null) {
						shown = stack.copyWithCount(1);
					}
				}
			}
			rows.add(new CounterRow(id.toString(), shown == null ? icon(effect) : shown, count));
		}
		return rows;
	}

	@Override
	protected List<CounterRow> samples() {
		return List.of(new CounterRow("sample:healing", icon(MobEffects.INSTANT_HEALTH.value()), SAMPLE_HEALING));
	}

	private boolean isSelectedForm(ItemStack stack) {
		for (PotionForm form : this.forms.get()) {
			if (form.matches(stack)) {
				return true;
			}
		}
		return false;
	}

	private static boolean carries(ItemStack stack, MobEffect effect) {
		PotionContents contents = stack.get(DataComponents.POTION_CONTENTS);
		if (contents == null) {
			return false;
		}
		for (MobEffectInstance instance : contents.getAllEffects()) {
			if (instance.getEffect().value() == effect) {
				return true;
			}
		}
		return false;
	}

	private ItemStack icon(MobEffect effect) {
		PotionForm form = this.forms.get().stream().findFirst().orElse(PotionForm.SPLASH);
		ItemStack stack = new ItemStack(form.item());
		MobEffectInstance instance = new MobEffectInstance(BuiltInRegistries.MOB_EFFECT.wrapAsHolder(effect), 1);
		stack.set(DataComponents.POTION_CONTENTS, new PotionContents(Optional.empty(), Optional.empty(), List.of(instance), Optional.empty()));
		return stack;
	}
}
