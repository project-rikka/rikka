package sh.rikka.client.mixin.skinlayers;

import net.minecraft.client.renderer.blockentity.state.SkullBlockRenderState;
import net.minecraft.resources.Identifier;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.mods.skinlayers.SkullTexture;

@Mixin(SkullBlockRenderState.class)
abstract class SkullBlockRenderStateMixin implements SkullTexture {
	@Unique
	private @Nullable Identifier rikka$skullTexture;

	@Override
	public @Nullable Identifier rikka$skullTexture() {
		return this.rikka$skullTexture;
	}

	@Override
	public void rikka$skullTexture(@Nullable Identifier texture) {
		this.rikka$skullTexture = texture;
	}
}
