package sh.rikka.client.mixin.fidelity.world;

import net.minecraft.client.MouseHandler;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(MouseHandler.class)
public interface MouseHandlerAccessor {
	@Accessor("xpos")
	void rikka$setXpos(double xpos);

	@Accessor("ypos")
	void rikka$setYpos(double ypos);
}
