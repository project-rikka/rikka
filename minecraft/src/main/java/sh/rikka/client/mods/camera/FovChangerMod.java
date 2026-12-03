package sh.rikka.client.mods.camera;

import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.ai.attributes.AttributeInstance;
import net.minecraft.world.entity.ai.attributes.AttributeModifier;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.item.CrossbowItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.TridentItem;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.IntSetting;

public final class FovChangerMod extends Mod {
	private static final Identifier SPRINTING = Identifier.withDefaultNamespace("sprinting");
	private static final Identifier SPEED_EFFECT = Identifier.withDefaultNamespace("effect.speed");
	private static final Identifier SLOWNESS_EFFECT = Identifier.withDefaultNamespace("effect.slowness");
	private static final float FLYING_FOV = 1.1F;
	private static final float SCOPING_FOV = 0.1F;
	private static final float DRAW_SHRINK = 0.15F;
	private static final float BOW_DRAW_TICKS = 20.0F;
	private static final float MIN_FACTOR = 0.05F;
	private static final float PERCENT = 100.0F;
	private static volatile @Nullable FovChangerMod active;

	private final BoolSetting overrideBase = bool("override_base", false);
	private final IntSetting baseFov = integer("base_fov", 90, 30, 170).visibleWhen(this.overrideBase::get);
	private final IntSetting transition = integer("transition", 50, 5, 100).step(5);
	private final IntSetting sprinting = integer("sprinting", 100, 0, 200).step(5);
	private final IntSetting speedEffect = integer("speed_effect", 100, 0, 200).step(5);
	private final IntSetting slownessEffect = integer("slowness_effect", 100, 0, 200).step(5);
	private final IntSetting flying = integer("flying", 100, 0, 200).step(5);
	private final IntSetting bow = integer("bow", 100, 0, 200).step(5);
	private final IntSetting crossbow = integer("crossbow", 0, 0, 200).step(5);
	private final IntSetting trident = integer("trident", 0, 0, 200).step(5);
	private final IntSetting spyglass = integer("spyglass", 100, 0, 200).step(5);
	private final IntSetting fluid = integer("fluid", 100, 0, 200).step(5);

	public FovChangerMod() {
		super("fov_changer", Category.VISUAL, "panorama_horizontal");
	}

	static @Nullable FovChangerMod active() {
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

	int baseFov(int vanilla) {
		return this.overrideBase.get() ? this.baseFov.get() : vanilla;
	}

	float approach() {
		return this.transition.get() / PERCENT;
	}

	float fluid(float vanilla) {
		return scaled(this.fluid, vanilla);
	}

	float modifier(AbstractClientPlayer player, boolean firstPerson, float effectScale) {
		float modifier = 1.0F;
		Abilities abilities = player.getAbilities();
		if (abilities.flying) {
			modifier *= scaled(this.flying, FLYING_FOV);
		}
		float walkingSpeed = abilities.getWalkingSpeed();
		if (walkingSpeed != 0.0F) {
			float speedFactor = (float) player.getAttributeValue(Attributes.MOVEMENT_SPEED) / walkingSpeed;
			modifier *= (speedFactor(player, speedFactor) + 1.0F) / 2.0F;
		}
		if (player.isUsingItem()) {
			modifier *= drawShrink(player, player.getUseItem());
			if (firstPerson && player.isScoping()) {
				return Mth.lerp(this.spyglass.get() / PERCENT, Mth.lerp(effectScale, 1.0F, modifier), SCOPING_FOV);
			}
		}
		return Mth.lerp(effectScale, 1.0F, modifier);
	}

	private float speedFactor(AbstractClientPlayer player, float speedFactor) {
		AttributeInstance speed = player.getAttribute(Attributes.MOVEMENT_SPEED);
		if (speed == null) {
			return speedFactor;
		}
		float sprint = multiplier(speed, SPRINTING);
		float boost = multiplier(speed, SPEED_EFFECT);
		float slowdown = multiplier(speed, SLOWNESS_EFFECT);
		float known = sprint * boost * slowdown;
		if (known <= MIN_FACTOR) {
			return speedFactor;
		}
		return speedFactor / known * scaled(this.sprinting, sprint) * scaled(this.speedEffect, boost) * scaled(this.slownessEffect, slowdown);
	}

	private float drawShrink(AbstractClientPlayer player, ItemStack used) {
		float ticks = player.getTicksUsingItem();
		if (used.is(Items.BOW)) {
			return shrink(ticks / BOW_DRAW_TICKS, this.bow);
		}
		if (used.is(Items.CROSSBOW)) {
			return shrink(ticks / Math.max(1, CrossbowItem.getChargeDuration(used, player)), this.crossbow);
		}
		return used.is(Items.TRIDENT) ? shrink(ticks / TridentItem.THROW_THRESHOLD_TIME, this.trident) : 1.0F;
	}

	private static float shrink(float progress, IntSetting strength) {
		return 1.0F - Mth.square(Math.min(progress, 1.0F)) * DRAW_SHRINK * strength.get() / PERCENT;
	}

	private static float multiplier(AttributeInstance attribute, Identifier id) {
		AttributeModifier modifier = attribute.getModifier(id);
		boolean multiplies = modifier != null && modifier.operation() == AttributeModifier.Operation.ADD_MULTIPLIED_TOTAL;
		return multiplies ? 1.0F + (float) modifier.amount() : 1.0F;
	}

	private static float scaled(IntSetting strength, float factor) {
		return Math.max(MIN_FACTOR, Mth.lerp(strength.get() / PERCENT, 1.0F, factor));
	}
}
