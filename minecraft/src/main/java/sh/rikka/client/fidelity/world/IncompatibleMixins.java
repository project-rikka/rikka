package sh.rikka.client.fidelity.world;

import java.lang.reflect.Field;
import java.util.List;
import java.util.Set;
import org.jspecify.annotations.Nullable;
import org.objectweb.asm.tree.ClassNode;
import org.spongepowered.asm.mixin.extensibility.IMixinConfigPlugin;
import org.spongepowered.asm.mixin.extensibility.IMixinInfo;
import sh.rikka.client.RikkaClient;

public final class IncompatibleMixins implements IMixinConfigPlugin {
	private static final String MIXIN_CONFIG = "org.spongepowered.asm.mixin.transformer.MixinConfig";
	private static final String APPLIED_MIXINS = "globalMixinList";
	private static final List<String> SKIPPED = List.of(
		"net.caffeinemc.mods.lithium.mixin.math.sine_lut.MthMixin",
		"net.fabricmc.fabric.mixin.client.entity.event.elytra.ClientPlayerEntityMixin",
		"net.fabricmc.fabric.mixin.entity.event.elytra.LivingEntityMixin",
		"net.fabricmc.fabric.mixin.entity.event.elytra.PlayerEntityMixin"
	);

	@Override
	@SuppressWarnings("unchecked")
	public void onLoad(String mixinPackage) {
		try {
			Field applied = Class.forName(MIXIN_CONFIG).getDeclaredField(APPLIED_MIXINS);
			applied.setAccessible(true);
			((Set<String>) applied.get(null)).addAll(SKIPPED);
		} catch (ReflectiveOperationException failure) {
			RikkaClient.LOGGER.error("failed to keep other mods' mixins away from the legacy math and elytra code", failure);
		}
	}

	@Override
	public @Nullable String getRefMapperConfig() {
		return null;
	}

	@Override
	public boolean shouldApplyMixin(String targetClassName, String mixinClassName) {
		return true;
	}

	@Override
	public void acceptTargets(Set<String> myTargets, Set<String> otherTargets) {
	}

	@Override
	public @Nullable List<String> getMixins() {
		return null;
	}

	@Override
	public void preApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {
	}

	@Override
	public void postApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {
	}
}
