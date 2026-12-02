package sh.rikka.client.mods.hud.panel;

import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.Rikka;
import os.rikka.View;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.ui.hud.style.HudLook;

public final class ArmorStatusMod extends OverlayHudMod {
	private static final List<EquipmentSlot> ARMOR = List.of(EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET);
	private static final float ITEM = 16.0F * UNITS_PER_GUI_PIXEL;
	private static final float PADDING = 6.0F;
	private static final float ROW_GAP = 4.0F;
	private static final float COLUMN_GAP = 6.0F;
	private static final float TEXT_GAP = 8.0F;
	private static final float BELOW_GAP = 2.0F;
	private static final float TEXT_SIZE = 13.0F;
	private static final float TEXT_HEIGHT = 16.0F;

	private final EnumSetting<ArmorLayout> layout = choice("layout", ArmorLayout.VERTICAL);
	private final EnumSetting<DurabilityText> durability = choice("durability", DurabilityText.VALUE);
	private final BoolSetting heldItem = bool("held_item", false);
	private final BoolSetting background = bool("background", true);

	public ArmorStatusMod(ScreenPosition defaultPosition) {
		super("armor_status", defaultPosition, "shield");
	}

	@Override
	public float width() {
		int count = stacks().size();
		if (this.layout.get() == ArmorLayout.VERTICAL) {
			float text = textWidth();
			return PADDING * 2.0F + ITEM + (text > 0.0F ? TEXT_GAP + text : 0.0F);
		}
		return PADDING * 2.0F + count * cellWidth() + (count - 1) * COLUMN_GAP;
	}

	@Override
	public float height() {
		int count = stacks().size();
		if (this.layout.get() == ArmorLayout.VERTICAL) {
			return PADDING * 2.0F + count * ITEM + (count - 1) * ROW_GAP;
		}
		return PADDING * 2.0F + ITEM + (textWidth() > 0.0F ? BELOW_GAP + TEXT_HEIGHT : 0.0F);
	}

	@Override
	protected void view(View view, HudLook look) {
		List<ItemStack> stacks = stacks();
		Element panel = view.box(() -> {
			if (this.layout.get() == ArmorLayout.VERTICAL) {
				vertical(view, look, stacks);
			} else {
				horizontal(view, look, stacks);
			}
		}).fillWidth().fillHeight().padding(PADDING);
		if (this.background.get()) {
			look.panel(panel);
		}
	}

	@Override
	protected void extract(HudCanvas canvas) {
		List<ItemStack> stacks = stacks();
		float cell = cellWidth();
		for (int index = 0; index < stacks.size(); index++) {
			if (this.layout.get() == ArmorLayout.VERTICAL) {
				canvas.item(stacks.get(index), PADDING, PADDING + index * (ITEM + ROW_GAP), ITEM);
			} else {
				canvas.item(stacks.get(index), PADDING + index * (cell + COLUMN_GAP) + (cell - ITEM) / 2.0F, PADDING, ITEM);
			}
		}
	}

	private void vertical(View view, HudLook look, List<ItemStack> stacks) {
		view.column(() -> {
			for (ItemStack stack : stacks) {
				view.row(() -> {
					slot(view);
					label(view, look, stack);
				}).height(ITEM).gap(TEXT_GAP).alignItems(Align.CENTER);
			}
		}).fillWidth().fillHeight().gap(ROW_GAP);
	}

	private void horizontal(View view, HudLook look, List<ItemStack> stacks) {
		float cell = cellWidth();
		view.row(() -> {
			for (ItemStack stack : stacks) {
				view.column(() -> {
					slot(view);
					label(view, look, stack);
				}).width(cell).shrink(0.0F).gap(BELOW_GAP).alignItems(Align.CENTER);
			}
		}).fillWidth().fillHeight().gap(COLUMN_GAP);
	}

	private static void slot(View view) {
		view.box(() -> {
		}).width(ITEM).height(ITEM).shrink(0.0F);
	}

	private void label(View view, HudLook look, ItemStack stack) {
		String text = this.durability.get().label(stack);
		if (!text.isEmpty()) {
			look.text(view.text(text).textSize(TEXT_SIZE).textNoWrap());
		}
	}

	private float cellWidth() {
		return Math.max(ITEM, textWidth());
	}

	private float textWidth() {
		float widest = 0.0F;
		for (ItemStack stack : stacks()) {
			String text = this.durability.get().widestLabel(stack);
			if (!text.isEmpty()) {
				widest = Math.max(widest, Rikka.textWidth(text, TEXT_SIZE));
			}
		}
		return (float) Math.ceil(widest);
	}

	private List<ItemStack> stacks() {
		LocalPlayer player = Minecraft.getInstance().player;
		boolean held = this.heldItem.get();
		ItemStack[] stacks = new ItemStack[ARMOR.size() + (held ? 1 : 0)];
		for (int index = 0; index < ARMOR.size(); index++) {
			stacks[index] = player == null ? ItemStack.EMPTY : player.getItemBySlot(ARMOR.get(index));
		}
		if (held) {
			stacks[ARMOR.size()] = player == null ? ItemStack.EMPTY : player.getMainHandItem();
		}
		return List.of(stacks);
	}
}
