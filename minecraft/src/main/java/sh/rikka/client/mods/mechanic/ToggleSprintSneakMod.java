package sh.rikka.client.mods.mechanic;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.Optional;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Util;
import net.minecraft.world.entity.player.Player;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.InputAction;
import sh.rikka.client.game.event.KeyInputEvent;
import sh.rikka.client.game.event.MouseInputEvent;
import sh.rikka.client.game.event.TickEvent;

public final class ToggleSprintSneakMod extends SimpleHudMod {
	private static final MovementStatus PREVIEW = MovementStatus.SPRINTING_TOGGLED;

	private static volatile @Nullable ToggleSprintSneakMod active;

	private final EnumSetting<SprintMode> sprint = choice("sprint", SprintMode.TOGGLE);
	private final EnumSetting<SneakMode> sneak = choice("sneak", SneakMode.HOLD);
	private final BoolSetting doubleTap = bool("double_tap", true);
	private final BoolSetting flyBoost = bool("fly_boost", true);
	private final IntSetting flyBoostAmount = integer("fly_boost_amount", 4, 2, 8).visibleWhen(this.flyBoost::get);
	private final BoolSetting hud = bool("hud", true);
	private final ToggleKey sprintKey = new ToggleKey();
	private final ToggleKey sneakKey = new ToggleKey();
	private Optional<MovementStatus> status = Optional.empty();

	public ToggleSprintSneakMod(ScreenPosition defaultPosition) {
		super("toggle_sprint_sneak", Category.MECHANIC, defaultPosition, "sprint");
		this.sprint.onChange(mode -> this.sprintKey.clear());
		this.sneak.onChange(mode -> this.sneakKey.clear());
	}

	static @Nullable ToggleSprintSneakMod active() {
		return active;
	}

	@Override
	public Optional<BoolSetting> visibility() {
		return Optional.of(this.hud);
	}

	@Override
	protected void onEnable() {
		active = this;
		releaseKeys();
	}

	@Override
	protected void onDisable() {
		releaseKeys();
		active = null;
		this.status = Optional.empty();
	}

	boolean owns(KeyMapping key) {
		Options options = Minecraft.getInstance().options;
		return key == options.keySprint || key == options.keyShift;
	}

	boolean resolve(KeyMapping key, boolean down) {
		Options options = Minecraft.getInstance().options;
		if (key == options.keySprint) {
			return down || sprintEngaged();
		}
		if (key == options.keyShift) {
			return down || sneakEngaged();
		}
		return down;
	}

	int sprintWindow(int window) {
		return this.doubleTap.get() ? window : 0;
	}

	float flyBoost(Player player) {
		return boosts(player) ? this.flyBoostAmount.get() : 1.0F;
	}

	@EventHandler
	private void onKeyInput(KeyInputEvent event) {
		press(event.key(), event.action());
	}

	@EventHandler
	private void onMouseInput(MouseInputEvent event) {
		press(event.key(), event.action());
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		this.status = status();
	}

	@Override
	protected boolean shows() {
		return shown().isPresent();
	}

	@Override
	protected String label() {
		return shown().map(status -> translate(status.translationSuffix())).orElse("");
	}

	@Override
	protected String shownIcon() {
		return shown().map(MovementStatus::icon).orElse(icon());
	}

	@Override
	protected @Nullable String phase() {
		return shown().map(MovementStatus::name).orElse(null);
	}

	private void press(InputConstants.Key key, InputAction action) {
		Minecraft minecraft = Minecraft.getInstance();
		Options options = minecraft.options;
		boolean inGame = minecraft.gui.screen() == null;
		long now = Util.getNanos();
		if (options.keySprint.matches(key)) {
			route(this.sprintKey, action, now, inGame && this.sprint.get() == SprintMode.TOGGLE);
		}
		if (options.keyShift.matches(key)) {
			LocalPlayer player = minecraft.player;
			route(this.sneakKey, action, now, inGame && this.sneak.get() == SneakMode.TOGGLE && player != null && sneakApplies(player));
		}
	}

	private static void route(ToggleKey key, InputAction action, long now, boolean toggles) {
		switch (action) {
			case PRESS -> {
				if (toggles) {
					key.press(now);
				}
			}
			case RELEASE -> key.release(now);
			case REPEAT -> {
			}
		}
	}

	private boolean sprintEngaged() {
		if (Minecraft.getInstance().gui.screen() != null) {
			return false;
		}
		return switch (this.sprint.get()) {
			case HOLD -> false;
			case TOGGLE -> this.sprintKey.isToggled();
			case ALWAYS -> true;
		};
	}

	private boolean sneakEngaged() {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		return minecraft.gui.screen() == null && this.sneakKey.isToggled() && player != null && sneakApplies(player);
	}

	private static boolean sneakApplies(LocalPlayer player) {
		return !player.getAbilities().flying && !player.isPassenger();
	}

	private boolean boosts(Player player) {
		return this.flyBoost.get()
			&& player instanceof LocalPlayer
			&& player.getAbilities().flying
			&& player.isSprinting()
			&& (player.isCreative() || player.isSpectator());
	}

	private Optional<MovementStatus> shown() {
		return this.status.isEmpty() && editing() ? Optional.of(PREVIEW) : this.status;
	}

	private Optional<MovementStatus> status() {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		if (player == null) {
			return Optional.empty();
		}
		Options options = minecraft.options;
		boolean sneakDown = options.keyShift.isDown();
		if (player.getAbilities().flying) {
			if (sneakDown) {
				return Optional.of(MovementStatus.DESCENDING);
			}
			return Optional.of(boosts(player) ? MovementStatus.FLYING_BOOSTED : MovementStatus.FLYING);
		}
		if (player.isPassenger()) {
			return Optional.of(sneakDown ? MovementStatus.DISMOUNTING : MovementStatus.RIDING);
		}
		long now = Util.getNanos();
		switch (this.sneakKey.engagement(sneakDown, now)) {
			case TOGGLED -> {
				return Optional.of(MovementStatus.SNEAKING_TOGGLED);
			}
			case HELD -> {
				return Optional.of(MovementStatus.SNEAKING_HELD);
			}
			case OFF -> {
			}
		}
		if (this.sprint.get() == SprintMode.ALWAYS) {
			return Optional.of(MovementStatus.SPRINTING_ALWAYS);
		}
		return switch (this.sprintKey.engagement(options.keySprint.isDown(), now)) {
			case TOGGLED -> Optional.of(MovementStatus.SPRINTING_TOGGLED);
			case HELD -> Optional.of(MovementStatus.SPRINTING_HELD);
			case OFF -> player.isSprinting() ? Optional.of(MovementStatus.SPRINTING_VANILLA) : Optional.empty();
		};
	}

	private void releaseKeys() {
		this.sprintKey.clear();
		this.sneakKey.clear();
		Options options = Minecraft.getInstance().options;
		if (options == null) {
			return;
		}
		if (options.toggleSprint().get()) {
			options.keySprint.setDown(false);
		}
		if (options.toggleCrouch().get()) {
			options.keyShift.setDown(false);
		}
	}
}
