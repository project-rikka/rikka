package sh.rikka.client.mixin.fidelity.movement;

import net.minecraft.client.player.ClientInput;
import net.minecraft.world.phys.Vec2;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(ClientInput.class)
interface ClientInputAccessor {
	@Accessor("moveVector")
	void rikka$setMoveVector(Vec2 moveVector);
}
