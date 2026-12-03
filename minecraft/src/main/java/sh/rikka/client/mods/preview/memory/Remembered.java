package sh.rikka.client.mods.preview.memory;

import com.mojang.serialization.Codec;
import com.mojang.serialization.MapCodec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.util.ExtraCodecs;
import net.minecraft.world.item.component.ItemContainerContents;
import net.minecraft.world.level.block.Block;

public record Remembered(Block block, Component title, int size, ItemContainerContents contents, long seenMillis) {
	static final MapCodec<Remembered> MAP_CODEC = RecordCodecBuilder.mapCodec(instance -> instance.group(
		BuiltInRegistries.BLOCK.byNameCodec().fieldOf("block").forGetter(Remembered::block),
		ComponentSerialization.CODEC.fieldOf("title").forGetter(Remembered::title),
		ExtraCodecs.intRange(1, ItemContainerContents.MAX_SIZE).fieldOf("size").forGetter(Remembered::size),
		ItemContainerContents.CODEC.optionalFieldOf("items", ItemContainerContents.EMPTY).forGetter(Remembered::contents),
		Codec.LONG.fieldOf("seen").forGetter(Remembered::seenMillis)
	).apply(instance, Remembered::new));

	Remembered seenAt(long millis) {
		return new Remembered(this.block, this.title, this.size, this.contents, millis);
	}
}
