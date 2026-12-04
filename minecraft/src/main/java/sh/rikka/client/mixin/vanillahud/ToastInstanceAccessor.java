package sh.rikka.client.mixin.vanillahud;

import net.minecraft.client.gui.components.toasts.Toast;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(targets = "net.minecraft.client.gui.components.toasts.ToastManager$ToastInstance")
public interface ToastInstanceAccessor {
	@Accessor("toast")
	Toast rikka$toast();

	@Accessor("firstSlotIndex")
	int rikka$firstSlotIndex();

	@Accessor("occupiedSlotCount")
	int rikka$occupiedSlotCount();
}
