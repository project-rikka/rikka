package sh.rikka.client.mods.counter;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.resources.language.I18n;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.DisconnectEvent;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.game.inventory.InventoryScan;
import sh.rikka.client.ui.Smoothed;

public final class TotemCounterMod extends CounterHudMod {
	private static final float PULSE_MILLIS = 450.0F;
	private static final float PULSE_EPSILON = 0.01F;
	private static final int SAMPLE_TOTEMS = 2;
	private static final int SAMPLE_POPS = 1;
	private static volatile @Nullable TotemCounterMod active;

	private final BoolSetting selfPops = bool("self_pops", true);
	private final BoolSetting nametag = bool("nametag", true);
	private final BoolSetting tabList = bool("tab_list", true);
	private final BoolSetting countColor = bool("count_color", true);
	private final Map<UUID, Integer> pops = new HashMap<>();
	private final Smoothed pulse = new Smoothed(PULSE_MILLIS, PULSE_EPSILON, 0.0F);

	public TotemCounterMod(ScreenPosition defaultPosition) {
		super("totem_counter", defaultPosition, "emergency");
	}

	static @Nullable TotemCounterMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		super.onDisable();
		active = null;
		this.pops.clear();
		this.pulse.snap(0.0F);
	}

	void popped(Entity entity) {
		if (!(entity instanceof Player)) {
			return;
		}
		this.pops.merge(entity.getUUID(), 1, Integer::sum);
		if (entity == Minecraft.getInstance().player) {
			this.pulse.snap(1.0F);
		}
	}

	@Nullable Component nametag(Entity entity, @Nullable Component vanilla) {
		return this.nametag.get() ? decorate(entity.getUUID(), vanilla) : vanilla;
	}

	Component tabName(UUID player, Component vanilla) {
		return this.tabList.get() ? decorate(player, vanilla) : vanilla;
	}

	private @Nullable Component decorate(UUID player, @Nullable Component name) {
		Integer count = this.pops.get(player);
		if (name == null || count == null) {
			return name;
		}
		MutableComponent suffix = Component.literal(" -" + count);
		return Component.empty().append(name).append(this.countColor.get() ? suffix.withStyle(ChatFormatting.RED) : suffix);
	}

	@EventHandler
	private void onTotemTick(TickEvent.Post event) {
		ClientLevel level = Minecraft.getInstance().level;
		if (level == null) {
			this.pops.clear();
			return;
		}
		this.pops.keySet().removeIf(id -> {
			Player player = level.getPlayerByUUID(id);
			return player != null && player.getHealth() <= 0.0F;
		});
	}

	@EventHandler
	private void onDisconnect(DisconnectEvent event) {
		this.pops.clear();
	}

	@Override
	protected List<CounterRow> rows(List<ItemStack> stacks) {
		int count = InventoryScan.count(stacks, Items.TOTEM_OF_UNDYING);
		LocalPlayer player = Minecraft.getInstance().player;
		int popped = player == null || !this.selfPops.get() ? 0 : this.pops.getOrDefault(player.getUUID(), 0);
		return List.of(new CounterRow("totem", new ItemStack(Items.TOTEM_OF_UNDYING), count, detail(popped)));
	}

	@Override
	protected List<CounterRow> samples() {
		return List.of(new CounterRow("totem", new ItemStack(Items.TOTEM_OF_UNDYING), SAMPLE_TOTEMS, detail(SAMPLE_POPS)));
	}

	@Override
	protected float emphasis(CounterRow row) {
		return this.pulse.value();
	}

	@Override
	protected boolean emphasized() {
		return this.pulse.update(0.0F) > 0.0F;
	}

	private String detail(int popped) {
		return popped > 0 ? I18n.get(translationKey() + ".popped", popped) : "";
	}
}
