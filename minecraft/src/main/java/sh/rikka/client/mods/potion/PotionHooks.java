package sh.rikka.client.mods.potion;

public final class PotionHooks {
	private PotionHooks() {
	}

	public static boolean vanillaEffectsShown() {
		PotionStatusMod potionStatus = PotionStatusMod.active();
		return potionStatus == null || !potionStatus.hidesVanillaEffects();
	}
}
