package sh.rikka.client.resource.legacy.gui;

import java.io.IOException;
import java.util.Optional;
import sh.rikka.client.resource.legacy.conversion.Asset;
import sh.rikka.client.resource.legacy.conversion.Assets;
import sh.rikka.client.resource.legacy.conversion.Conversion;
import sh.rikka.client.resource.legacy.conversion.Upgrade;

public final class SpriteMetadata implements Upgrade {
	@Override
	public void apply(Conversion conversion) throws IOException {
		Assets assets = conversion.assets();
		for (String path : assets.paths(Assets.TEXTURES + GuiStyle.SPRITES)) {
			String meta = path + Assets.MCMETA;
			if (!path.endsWith(Assets.PNG) || assets.has(meta)) {
				continue;
			}
			Optional<byte[]> vanilla = conversion.vanilla().read(meta);
			if (vanilla.isPresent()) {
				assets.put(meta, Asset.bytes(vanilla.get()));
			}
		}
	}
}
