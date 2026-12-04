package sh.rikka.client.mods.preview.memory;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.Util;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.ItemContainerContents;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ChestBlock;
import net.minecraft.world.level.block.EnderChestBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.ChestType;
import net.minecraft.world.phys.BlockHitResult;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import sh.rikka.client.core.event.EventBus;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.game.event.BlockUpdateEvent;
import sh.rikka.client.game.event.DisconnectEvent;
import sh.rikka.client.game.event.TickEvent;

public final class ContainerMemory {
	private static final Logger LOGGER = LoggerFactory.getLogger(ContainerMemory.class);
	private static final long OPEN_WINDOW_NANOS = TimeUnit.SECONDS.toNanos(5);
	private static final long AUTOSAVE_NANOS = TimeUnit.MINUTES.toNanos(1);
	private static final long CLOSE_TIMEOUT_SECONDS = 5;
	private static final int ENDER_CHEST_SIZE = 27;
	private static volatile @Nullable ContainerMemory recording;

	private final Path folder;
	private final EventBus events;
	private final ExecutorService writer = Executors.newSingleThreadExecutor(task -> {
		Thread thread = new Thread(task, "Rikka Container Memory");
		thread.setDaemon(true);
		return thread;
	});
	private final Map<Location, Entry> entries = new HashMap<>();
	private volatile Map<UUID, Remembered> enderChests = Map.of();
	private int holders;
	private boolean entered;
	private @Nullable WorldKey world;
	private @Nullable RegistryAccess registries;
	private @Nullable CompletableFuture<Optional<MemoryFile.Data>> loading;
	private @Nullable Interaction interaction;
	private @Nullable Session session;
	private boolean dirty;
	private long savedAt;

	public ContainerMemory(Path folder, EventBus events) {
		this.folder = folder;
		this.events = events;
	}

	public static @Nullable ContainerMemory recording() {
		return recording;
	}

	public void retain() {
		if (this.holders++ == 0) {
			this.events.subscribe(this);
			recording = this;
		}
	}

	public void release() {
		if (this.holders == 0) {
			throw new IllegalStateException("container memory is not retained");
		}
		if (--this.holders == 0) {
			recording = null;
			this.events.unsubscribe(this);
			leave(false);
		}
	}

	public void close() {
		this.writer.shutdown();
		try {
			if (!this.writer.awaitTermination(CLOSE_TIMEOUT_SECONDS, TimeUnit.SECONDS)) {
				LOGGER.warn("container memory writes did not finish in time");
			}
		} catch (InterruptedException interrupted) {
			Thread.currentThread().interrupt();
		}
	}

	public @Nullable Remembered at(Level level, BlockPos pos) {
		BlockState state = level.getBlockState(pos);
		if (state.getBlock() instanceof EnderChestBlock) {
			return enderChest();
		}
		Entry entry = this.entries.get(new Location(level.dimension(), pos.asLong()));
		if (entry == null) {
			return null;
		}
		if (!entry.matches(pos, state)) {
			forget(entry);
			return null;
		}
		return entry.remembered;
	}

	public @Nullable Remembered enderChest() {
		LocalPlayer player = Minecraft.getInstance().player;
		return player == null ? null : this.enderChests.get(player.getUUID());
	}

	public void interacted(BlockHitResult hit) {
		ClientLevel level = Minecraft.getInstance().level;
		if (level != null) {
			this.interaction = new Interaction(level.dimension(), hit.getBlockPos().immutable(), Util.getNanos());
		}
	}

	public void opened(int containerId, Component title) {
		Interaction last = this.interaction;
		this.interaction = null;
		this.session = null;
		Minecraft minecraft = Minecraft.getInstance();
		ClientLevel level = minecraft.level;
		LocalPlayer player = minecraft.player;
		if (last == null || level == null || player == null || Util.getNanos() - last.at > OPEN_WINDOW_NANOS || !level.dimension().equals(last.dimension)) {
			return;
		}
		Target target = target(level, last.pos, player);
		if (target != null) {
			this.session = new Session(containerId, target, title);
		}
	}

	public void contentsArrived(int containerId) {
		Session current = this.session;
		LocalPlayer player = Minecraft.getInstance().player;
		if (current != null && player != null && current.containerId == containerId) {
			current.received = true;
			capture(player.containerMenu, current, false);
		}
	}

	public void closing(AbstractContainerMenu menu) {
		Session current = this.session;
		if (current != null && current.containerId == menu.containerId) {
			if (current.received) {
				capture(menu, current, true);
			}
			this.session = null;
		}
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		Minecraft minecraft = Minecraft.getInstance();
		ClientLevel level = minecraft.level;
		LocalPlayer player = minecraft.player;
		if (level == null || player == null) {
			return;
		}
		WorldKey key = WorldKey.of(minecraft);
		if (!this.entered || !Objects.equals(key, this.world)) {
			leave(false);
			enter(key, level.registryAccess());
		}
		Session current = this.session;
		if (current != null && player.containerMenu.containerId != current.containerId) {
			this.session = null;
		}
		if (this.dirty && this.loading == null && Util.getNanos() - this.savedAt > AUTOSAVE_NANOS) {
			save(false);
		}
	}

	@EventHandler
	private void onBlockUpdate(BlockUpdateEvent event) {
		ClientLevel level = Minecraft.getInstance().level;
		if (level == null) {
			return;
		}
		Entry entry = this.entries.get(new Location(level.dimension(), event.pos().asLong()));
		if (entry != null && !entry.matches(event.pos(), level.getBlockState(event.pos()))) {
			forget(entry);
		}
	}

	@EventHandler
	private void onDisconnect(DisconnectEvent event) {
		Session current = this.session;
		LocalPlayer player = Minecraft.getInstance().player;
		if (current != null && current.received && player != null && player.containerMenu.containerId == current.containerId) {
			capture(player.containerMenu, current, true);
		}
		leave(true);
	}

	private void enter(@Nullable WorldKey key, RegistryAccess access) {
		this.entered = true;
		this.world = key;
		this.registries = access;
		this.savedAt = Util.getNanos();
		if (key == null) {
			return;
		}
		Path file = key.resolve(this.folder);
		CompletableFuture<Optional<MemoryFile.Data>> load = CompletableFuture.supplyAsync(() -> read(file, access), this.writer);
		this.loading = load;
		load.thenAcceptAsync(data -> {
			if (this.loading == load) {
				this.loading = null;
				data.ifPresent(this::restore);
			}
		}, Minecraft.getInstance());
	}

	private static Optional<MemoryFile.Data> read(Path file, RegistryAccess access) {
		try {
			return MemoryFile.read(file, access);
		} catch (IOException failure) {
			LOGGER.warn("failed to read container memory {}", file, failure);
			return Optional.empty();
		}
	}

	private void restore(MemoryFile.Data data) {
		for (MemoryFile.Placed stored : data.containers()) {
			Entry entry = new Entry(stored.dimension(), stored.positions(), stored.remembered());
			boolean seenSince = entry.positions.stream().anyMatch(pos -> this.entries.containsKey(new Location(entry.dimension, pos.asLong())));
			if (!seenSince) {
				for (BlockPos pos : entry.positions) {
					this.entries.put(new Location(entry.dimension, pos.asLong()), entry);
				}
			}
		}
		Map<UUID, Remembered> ender = new HashMap<>(this.enderChests);
		for (MemoryFile.Ender stored : data.enderChests()) {
			ender.putIfAbsent(stored.player(), stored.remembered());
		}
		this.enderChests = Map.copyOf(ender);
	}

	private void leave(boolean wait) {
		CompletableFuture<Optional<MemoryFile.Data>> load = this.loading;
		if (load != null) {
			this.loading = null;
			load.join().ifPresent(this::restore);
		}
		if (this.dirty) {
			save(wait);
		}
		this.entries.clear();
		this.enderChests = Map.of();
		this.entered = false;
		this.world = null;
		this.registries = null;
		this.interaction = null;
		this.session = null;
	}

	private void save(boolean wait) {
		this.dirty = false;
		this.savedAt = Util.getNanos();
		WorldKey key = this.world;
		RegistryAccess access = this.registries;
		if (key == null || access == null) {
			return;
		}
		Path file = key.resolve(this.folder);
		MemoryFile.Data data = snapshot();
		CompletableFuture<Void> write = CompletableFuture.runAsync(() -> {
			try {
				MemoryFile.write(file, data, access);
			} catch (IOException failure) {
				LOGGER.warn("failed to write container memory {}", file, failure);
			}
		}, this.writer);
		if (wait) {
			write.join();
		}
	}

	private MemoryFile.Data snapshot() {
		Map<Entry, Boolean> unique = new IdentityHashMap<>();
		List<MemoryFile.Placed> containers = new ArrayList<>();
		for (Entry entry : this.entries.values()) {
			if (unique.put(entry, Boolean.TRUE) == null) {
				containers.add(new MemoryFile.Placed(entry.dimension, entry.positions, entry.remembered));
			}
		}
		List<MemoryFile.Ender> ender = new ArrayList<>();
		this.enderChests.forEach((player, remembered) -> ender.add(new MemoryFile.Ender(player, remembered)));
		return new MemoryFile.Data(containers, ender);
	}

	private void capture(AbstractContainerMenu menu, Session current, boolean closing) {
		List<ItemStack> items = contents(menu, current.target.size());
		if (items == null) {
			this.session = null;
			return;
		}
		ItemContainerContents contents = ItemContainerContents.fromItems(items);
		long now = System.currentTimeMillis();
		switch (current.target) {
			case BlockTarget block -> rememberPlaced(block, current.title, contents, now, closing);
			case EnderTarget ender -> rememberEnderChest(ender.player, current.title, contents, now, closing);
		}
	}

	private void rememberPlaced(BlockTarget target, Component title, ItemContainerContents contents, long now, boolean closing) {
		Entry previous = this.entries.get(new Location(target.dimension, target.positions.getFirst().asLong()));
		boolean changed = previous == null
			|| !previous.positions.equals(target.positions)
			|| previous.remembered.block() != target.block
			|| !previous.remembered.contents().equals(contents)
			|| !previous.remembered.title().equals(title);
		if (!changed && !closing) {
			return;
		}
		if (previous != null) {
			forget(previous);
		}
		Entry entry = new Entry(target.dimension, target.positions, new Remembered(target.block, title, target.size, contents, now));
		for (BlockPos pos : target.positions) {
			this.entries.put(new Location(target.dimension, pos.asLong()), entry);
		}
		this.dirty = true;
	}

	private void rememberEnderChest(UUID player, Component title, ItemContainerContents contents, long now, boolean closing) {
		Remembered previous = this.enderChests.get(player);
		boolean changed = previous == null || !previous.contents().equals(contents) || !previous.title().equals(title);
		if (!changed && !closing) {
			return;
		}
		Map<UUID, Remembered> next = new HashMap<>(this.enderChests);
		next.put(player, changed ? new Remembered(Blocks.ENDER_CHEST, title, ENDER_CHEST_SIZE, contents, now) : previous.seenAt(now));
		this.enderChests = Map.copyOf(next);
		this.dirty = true;
	}

	private void forget(Entry entry) {
		for (BlockPos pos : entry.positions) {
			this.entries.remove(new Location(entry.dimension, pos.asLong()), entry);
		}
		this.dirty = true;
	}

	private static @Nullable List<ItemStack> contents(AbstractContainerMenu menu, int size) {
		if (menu.slots.isEmpty()) {
			return null;
		}
		Container container = menu.slots.getFirst().container;
		if (container instanceof Inventory || container.getContainerSize() != size) {
			return null;
		}
		ItemStack[] items = new ItemStack[size];
		Arrays.fill(items, ItemStack.EMPTY);
		for (Slot slot : menu.slots) {
			int index = slot.getContainerSlot();
			if (slot.container == container && index >= 0 && index < size) {
				items[index] = slot.getItem().copy();
			}
		}
		return Arrays.asList(items);
	}

	private static @Nullable Target target(ClientLevel level, BlockPos pos, LocalPlayer player) {
		BlockState state = level.getBlockState(pos);
		if (state.getBlock() instanceof EnderChestBlock) {
			return new EnderTarget(player.getUUID());
		}
		if (!(level.getBlockEntity(pos) instanceof Container container)) {
			return null;
		}
		List<BlockPos> positions = positions(pos, state);
		return new BlockTarget(level.dimension(), positions, state.getBlock(), container.getContainerSize() * positions.size());
	}

	private static List<BlockPos> positions(BlockPos pos, BlockState state) {
		if (!(state.getBlock() instanceof ChestBlock) || state.getValue(ChestBlock.TYPE) == ChestType.SINGLE) {
			return List.of(pos.immutable());
		}
		BlockPos other = ChestBlock.getConnectedBlockPos(pos, state);
		return pos.asLong() < other.asLong() ? List.of(pos.immutable(), other) : List.of(other, pos.immutable());
	}

	private record Location(ResourceKey<Level> dimension, long pos) {
	}

	private record Interaction(ResourceKey<Level> dimension, BlockPos pos, long at) {
	}

	private sealed interface Target permits BlockTarget, EnderTarget {
		int size();
	}

	private record BlockTarget(ResourceKey<Level> dimension, List<BlockPos> positions, Block block, int size) implements Target {
	}

	private record EnderTarget(UUID player) implements Target {
		@Override
		public int size() {
			return ENDER_CHEST_SIZE;
		}
	}

	private static final class Session {
		private final int containerId;
		private final Target target;
		private final Component title;
		private boolean received;

		Session(int containerId, Target target, Component title) {
			this.containerId = containerId;
			this.target = target;
			this.title = title;
		}
	}

	private static final class Entry {
		private final ResourceKey<Level> dimension;
		private final List<BlockPos> positions;
		private final Remembered remembered;

		Entry(ResourceKey<Level> dimension, List<BlockPos> positions, Remembered remembered) {
			this.dimension = dimension;
			this.positions = List.copyOf(positions);
			this.remembered = remembered;
		}

		boolean matches(BlockPos pos, BlockState state) {
			return state.getBlock() == this.remembered.block() && positions(pos, state).equals(this.positions);
		}
	}
}
