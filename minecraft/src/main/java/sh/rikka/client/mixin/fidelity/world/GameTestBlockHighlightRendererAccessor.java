package sh.rikka.client.mixin.fidelity.world;

import java.util.Map;
import net.minecraft.client.renderer.debug.GameTestBlockHighlightRenderer;
import net.minecraft.core.BlockPos;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(GameTestBlockHighlightRenderer.class)
public interface GameTestBlockHighlightRendererAccessor {
	@Accessor("markers")
	Map<BlockPos, Object> rikka$markers();
}
