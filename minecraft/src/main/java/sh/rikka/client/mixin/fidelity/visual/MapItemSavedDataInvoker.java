package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.world.level.LevelAccessor;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;

@Mixin(MapItemSavedData.class)
interface MapItemSavedDataInvoker {
	@Invoker("calculateRotation")
	byte rikka$calculateRotation(@Nullable LevelAccessor level, double yRot);
}
