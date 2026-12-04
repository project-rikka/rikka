package sh.rikka.client.mods.preview.memory;

import com.mojang.serialization.Codec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import java.io.EOFException;
import java.io.IOException;
import java.io.UTFDataFormatException;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.zip.ZipException;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.UUIDUtil;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtException;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.ReportedNbtException;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.Level;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import sh.rikka.client.core.config.AtomicFiles;

final class MemoryFile {
	private static final Logger LOGGER = LoggerFactory.getLogger(MemoryFile.class);
	private static final Codec<Data> CODEC = RecordCodecBuilder.create(instance -> instance.group(
		Placed.CODEC.listOf().optionalFieldOf("containers", List.of()).forGetter(Data::containers),
		Ender.CODEC.listOf().optionalFieldOf("ender_chests", List.of()).forGetter(Data::enderChests)
	).apply(instance, Data::new));

	private MemoryFile() {
	}

	static Optional<Data> read(Path file, HolderLookup.Provider registries) throws IOException {
		CompoundTag tag;
		try {
			tag = NbtIo.readCompressed(file, NbtAccounter.unlimitedHeap());
		} catch (NoSuchFileException missing) {
			return Optional.empty();
		} catch (ZipException | EOFException | UTFDataFormatException | NbtException | ReportedNbtException corrupt) {
			AtomicFiles.moveAside(file, corrupt.toString());
			return Optional.empty();
		}
		Optional<Data> data = CODEC.parse(registries.createSerializationContext(NbtOps.INSTANCE), tag)
			.resultOrPartial(error -> LOGGER.warn("skipped part of {}: {}", file, error));
		if (data.isEmpty()) {
			AtomicFiles.moveAside(file, "no readable container memory");
		}
		return data;
	}

	static void write(Path file, Data data, HolderLookup.Provider registries) throws IOException {
		CompoundTag tag = CODEC.encodeStart(registries.createSerializationContext(NbtOps.INSTANCE), data)
			.resultOrPartial(error -> LOGGER.warn("skipped part of {}: {}", file, error))
			.filter(CompoundTag.class::isInstance)
			.map(CompoundTag.class::cast)
			.orElseGet(CompoundTag::new);
		AtomicFiles.write(file, temporary -> NbtIo.writeCompressed(tag, temporary));
	}

	record Data(List<Placed> containers, List<Ender> enderChests) {
	}

	record Placed(ResourceKey<Level> dimension, List<BlockPos> positions, Remembered remembered) {
		static final Codec<Placed> CODEC = RecordCodecBuilder.create(instance -> instance.group(
			Level.RESOURCE_KEY_CODEC.fieldOf("dimension").forGetter(Placed::dimension),
			BlockPos.CODEC.listOf(1, 2).fieldOf("positions").forGetter(Placed::positions),
			Remembered.MAP_CODEC.forGetter(Placed::remembered)
		).apply(instance, Placed::new));
	}

	record Ender(UUID player, Remembered remembered) {
		static final Codec<Ender> CODEC = RecordCodecBuilder.create(instance -> instance.group(
			UUIDUtil.CODEC.fieldOf("player").forGetter(Ender::player),
			Remembered.MAP_CODEC.forGetter(Ender::remembered)
		).apply(instance, Ender::new));
	}
}
