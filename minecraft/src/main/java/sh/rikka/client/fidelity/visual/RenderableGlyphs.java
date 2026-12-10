package sh.rikka.client.fidelity.visual;

import com.viaversion.nbt.tag.CompoundTag;
import com.viaversion.nbt.tag.IntTag;
import com.viaversion.nbt.tag.MixedListTag;
import com.viaversion.nbt.tag.Tag;
import com.viaversion.viaversion.api.data.MappingDataLoader;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import it.unimi.dsi.fastutil.ints.Int2ObjectMap;
import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.util.Map;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class RenderableGlyphs {
	private static final String RESOURCE = "renderable-glyphs.nbt";
	private static final String LEGACY_FONT = "legacy";
	private static final String UNIHEX_FONT = "unihex";
	private static final ProtocolVersion UNIHEX_MAIN_FONT = ProtocolVersion.v1_20;

	private static volatile Glyphs glyphs;

	private RenderableGlyphs() {
	}

	public static boolean isRenderable(int codePoint) {
		Glyphs loaded = glyphs();
		ProtocolVersion version = ServerVersion.current();
		if (version.newerThanOrEqualTo(UNIHEX_MAIN_FONT)) {
			ProtocolVersion since = loaded.unihex.get(codePoint);
			return since == null || version.newerThanOrEqualTo(since);
		}

		ProtocolVersion since = loaded.legacy.get(codePoint);
		return since != null && version.newerThanOrEqualTo(since);
	}

	private static Glyphs glyphs() {
		Glyphs loaded = glyphs;
		if (loaded == null) {
			synchronized (RenderableGlyphs.class) {
				loaded = glyphs;
				if (loaded == null) {
					loaded = load();
					glyphs = loaded;
				}
			}
		}

		return loaded;
	}

	private static Glyphs load() {
		CompoundTag root;
		try (InputStream stream = RenderableGlyphs.class.getResourceAsStream(RESOURCE)) {
			if (stream == null) {
				throw new IllegalStateException("missing " + RESOURCE);
			}

			root = MappingDataLoader.MAPPINGS_READER.read(stream);
		} catch (IOException exception) {
			throw new UncheckedIOException("failed to read " + RESOURCE, exception);
		}

		return new Glyphs(fill(root.getCompoundTag(LEGACY_FONT)), fill(root.getCompoundTag(UNIHEX_FONT)));
	}

	private static Int2ObjectMap<ProtocolVersion> fill(CompoundTag tag) {
		Int2ObjectMap<ProtocolVersion> map = new Int2ObjectOpenHashMap<>();
		for (Map.Entry<String, Tag> entry : tag) {
			ProtocolVersion version = ProtocolVersion.getClosest(entry.getKey());
			if (version == null) {
				RikkaClient.LOGGER.warn("unknown protocol version {} in {}", entry.getKey(), RESOURCE);
				continue;
			}

			for (Tag element : (MixedListTag) entry.getValue()) {
				if (element instanceof IntTag codePoint) {
					map.put(codePoint.asInt(), version);
				} else if (element instanceof CompoundTag range) {
					int to = range.getInt("to");
					for (int codePoint = range.getInt("from"); codePoint <= to; codePoint++) {
						map.put(codePoint, version);
					}
				}
			}
		}

		return map;
	}

	private record Glyphs(Int2ObjectMap<ProtocolVersion> legacy, Int2ObjectMap<ProtocolVersion> unihex) {
	}
}
