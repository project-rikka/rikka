package sh.rikka.client.mods.appleskin;

import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import net.minecraft.world.food.FoodConstants;
import net.minecraft.world.food.FoodData;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.game.event.DisconnectEvent;
import sh.rikka.client.game.event.HitEvent;
import sh.rikka.client.game.event.HurtEvent;
import sh.rikka.client.game.event.JumpEvent;
import sh.rikka.client.game.event.TickEvent;

public final class AppleSkinMod extends Mod {
	private static final double FLASH_PERIOD_MILLIS = 1600.0;
	private static final float FLASH_LOW = -0.5F;
	private static final float FLASH_HIGH = 1.5F;
	private static volatile @Nullable AppleSkinMod active;

	private final BoolSetting saturationOverlay = bool("saturation_overlay", true);
	private final BoolSetting exhaustionUnderlay = bool("exhaustion_underlay", true);
	private final BoolSetting heldHunger = bool("held_hunger", true);
	private final BoolSetting heldSaturation = bool("held_saturation", true);
	private final BoolSetting heldHealth = bool("held_health", true);
	private final BoolSetting offhand = bool("offhand", true);
	private final BoolSetting flash = bool("flash", true);
	private final DoubleSetting flashAlpha = number("flash_alpha", 0.65, 0.1, 1.0).step(0.05);
	private final BoolSetting followShake = bool("follow_shake", true);
	private final BoolSetting tooltip = bool("tooltip", true);
	private final BoolSetting tooltipShift = bool("tooltip_shift", false).visibleWhen(this.tooltip::get);
	private final ExhaustionTracker tracker = new ExhaustionTracker();
	private final FoodOverlay food = new FoodOverlay(this);
	private final HealthOverlay health = new HealthOverlay(this);
	private volatile @Nullable Held held;

	public AppleSkinMod() {
		super("appleskin", Category.HUD, "nutrition");
	}

	static @Nullable AppleSkinMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
		this.held = null;
		this.tracker.reset();
	}

	FoodOverlay foodOverlay() {
		return this.food;
	}

	HealthOverlay healthOverlay() {
		return this.health;
	}

	@Nullable Held held() {
		return this.held;
	}

	boolean saturationOverlay() {
		return this.saturationOverlay.get();
	}

	boolean exhaustionUnderlay() {
		return this.exhaustionUnderlay.get();
	}

	boolean heldHunger() {
		return this.heldHunger.get();
	}

	boolean heldSaturation() {
		return this.heldSaturation.get();
	}

	boolean heldHealth() {
		return this.heldHealth.get();
	}

	boolean followShake() {
		return this.followShake.get();
	}

	boolean tooltip() {
		return this.tooltip.get();
	}

	boolean tooltipShift() {
		return this.tooltipShift.get();
	}

	float exhaustion() {
		return this.tracker.exhaustion();
	}

	float previewAlpha() {
		float peak = this.flashAlpha.getFloat();
		if (!this.flash.get()) {
			return peak;
		}
		double phase = Util.getMillis() % (long) FLASH_PERIOD_MILLIS / FLASH_PERIOD_MILLIS;
		double triangle = phase < 0.5 ? phase * 2.0 : (1.0 - phase) * 2.0;
		float wave = (float) (FLASH_LOW + (FLASH_HIGH - FLASH_LOW) * triangle);
		return Mth.clamp(wave, 0.0F, 1.0F) * peak;
	}

	void blockBroken() {
		this.tracker.add(FoodConstants.EXHAUSTION_MINE);
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		LocalPlayer player = Minecraft.getInstance().player;
		if (player == null) {
			this.held = null;
			return;
		}
		this.tracker.tick(player);
		this.held = hold(player);
	}

	@EventHandler
	private void onJump(JumpEvent event) {
		this.tracker.jumped(event.player());
	}

	@EventHandler
	private void onHit(HitEvent event) {
		this.tracker.add(FoodConstants.EXHAUSTION_ATTACK);
	}

	@EventHandler
	private void onHurt(HurtEvent event) {
		this.tracker.add(FoodConstants.EXHAUSTION_ATTACK);
	}

	@EventHandler
	private void onDisconnect(DisconnectEvent event) {
		this.tracker.reset();
		this.held = null;
	}

	private @Nullable Held hold(LocalPlayer player) {
		FoodValues values = FoodValues.of(player.getMainHandItem());
		if (values == null && this.offhand.get()) {
			values = FoodValues.of(player.getOffhandItem());
		}
		if (values == null) {
			return null;
		}
		FoodData data = player.getFoodData();
		int foodAfter = values.foodAfter(data.getFoodLevel());
		float saturationAfter = values.saturationAfter(foodAfter, data.getSaturationLevel());
		float maxHealth = player.getMaxHealth();
		float healing = Regeneration.natural(player.getHealth(), maxHealth, foodAfter, saturationAfter, this.tracker.exhaustion()) + values.regenerated();
		return new Held(values, foodAfter, saturationAfter, Math.min(healing, maxHealth - player.getHealth()));
	}
}
