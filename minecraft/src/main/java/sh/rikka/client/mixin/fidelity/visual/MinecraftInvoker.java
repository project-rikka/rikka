package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;

@Mixin(Minecraft.class)
public interface MinecraftInvoker {
	@Invoker("updateFontOptions")
	void rikka$updateFontOptions();
}
