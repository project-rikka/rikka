package sh.rikka.client.mods.preview;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.BlockPos;
import net.minecraft.world.Container;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

record ContainerLayout(int size, int columns) {
	private static final Logger LOGGER = LoggerFactory.getLogger(ContainerLayout.class);
	private static final int ROW = 9;
	private static final int SQUARE = 9;
	private static final int BOOKSHELF = 6;
	private static final int SQUARE_COLUMNS = 3;
	private static final Map<Block, Integer> CAPACITY = new ConcurrentHashMap<>();

	static ContainerLayout of(@Nullable Block block, int knownSize) {
		int size = Math.max(block == null ? 0 : capacity(block), knownSize);
		return new ContainerLayout(size, columns(size));
	}

	private static int capacity(Block block) {
		return CAPACITY.computeIfAbsent(block, ContainerLayout::measure);
	}

	private static int measure(Block block) {
		if (!(block instanceof EntityBlock entityBlock)) {
			return 0;
		}
		try {
			BlockEntity entity = entityBlock.newBlockEntity(BlockPos.ZERO, block.defaultBlockState());
			return entity instanceof Container container ? container.getContainerSize() : 0;
		} catch (RuntimeException failure) {
			LOGGER.warn("failed to measure the container of {}", block, failure);
			return 0;
		}
	}

	private static int columns(int size) {
		if (size == SQUARE || size == BOOKSHELF) {
			return SQUARE_COLUMNS;
		}
		return Math.clamp(size, 1, ROW);
	}
}
