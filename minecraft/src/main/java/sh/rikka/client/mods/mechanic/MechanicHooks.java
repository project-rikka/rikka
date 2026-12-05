package sh.rikka.client.mods.mechanic;

import net.minecraft.client.KeyMapping;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;

public final class MechanicHooks {
	private MechanicHooks() {
	}

	public static boolean hasMissTime(boolean vanilla) {
		return vanilla && !HitDelayFixMod.isActive();
	}

	public static boolean clearsJumpDelay(LivingEntity entity) {
		return NoJumpDelayMod.isActive() && entity instanceof LocalPlayer;
	}

	public static boolean keyDown(KeyMapping key, boolean down) {
		ToggleSprintSneakMod toggles = ToggleSprintSneakMod.active();
		boolean held = toggles == null ? down : toggles.resolve(key, down);
		SnapTapMod snapTap = SnapTapMod.active();
		return snapTap == null ? held : snapTap.resolve(key, held);
	}

	public static void keyPressed(KeyMapping key) {
		SnapTapMod snapTap = SnapTapMod.active();
		if (snapTap != null) {
			snapTap.pressed(key);
		}
	}

	public static boolean needsToggle(KeyMapping key, boolean vanilla) {
		ToggleSprintSneakMod toggles = ToggleSprintSneakMod.active();
		return vanilla && (toggles == null || !toggles.owns(key));
	}

	public static int sprintWindow(int window) {
		ToggleSprintSneakMod toggles = ToggleSprintSneakMod.active();
		return toggles == null ? window : toggles.sprintWindow(window);
	}

	public static float flyingSpeed(Player player, float speed) {
		ToggleSprintSneakMod toggles = ToggleSprintSneakMod.active();
		return toggles == null ? speed : speed * toggles.flyBoost(player);
	}
}
