package sh.rikka.client.mods.skinlayers;

import net.minecraft.resources.Identifier;
import org.jspecify.annotations.Nullable;

public interface SkullTexture {
	@Nullable Identifier rikka$skullTexture();

	void rikka$skullTexture(@Nullable Identifier texture);
}
