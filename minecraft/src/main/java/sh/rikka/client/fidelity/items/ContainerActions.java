package sh.rikka.client.fidelity.items;

import net.minecraft.world.item.ItemStack;

public interface ContainerActions {
	short rikka$nextActionId();

	void rikka$beginQuickMove();

	ItemStack rikka$quickMoveClaim();
}
