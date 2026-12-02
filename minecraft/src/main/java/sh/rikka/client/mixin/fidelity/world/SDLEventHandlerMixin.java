package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.platform.SDLEventHandler;
import net.minecraft.client.Minecraft;
import net.minecraft.client.input.KeyEvent;
import org.lwjgl.sdl.SDL_Event;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.ScreenInputQueue;

@Mixin(SDLEventHandler.class)
abstract class SDLEventHandlerMixin {
	@Shadow
	@Final
	private Minecraft minecraft;

	@Shadow
	private static long getWindowHandle(SDL_Event event) {
		throw new AssertionError();
	}

	@WrapOperation(method = "handleTextInputEvent", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Minecraft;execute(Ljava/lang/Runnable;)V"))
	private void rikka$queueText(Minecraft minecraft, Runnable input, Operation<Void> original) {
		if (!ScreenInputQueue.offer(minecraft, input)) {
			original.call(minecraft, input);
		}
	}

	@WrapOperation(
		method = {"handleMouseButtonEvent", "handleMouseWheelEvent"},
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Minecraft;execute(Ljava/lang/Runnable;)V")
	)
	private void rikka$queueMouse(Minecraft minecraft, Runnable input, Operation<Void> original) {
		if (!ScreenInputQueue.offerAtCursor(minecraft, input)) {
			original.call(minecraft, input);
		}
	}

	@WrapOperation(method = "handleKeyEvent", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Minecraft;execute(Ljava/lang/Runnable;)V"))
	private void rikka$queueKey(
		Minecraft minecraft, Runnable input, Operation<Void> original, @Local(argsOnly = true) SDL_Event event, @Local int action, @Local KeyEvent key
	) {
		long window = getWindowHandle(event);
		Runnable press = () -> this.minecraft.keyboardHandler.keyPress(window, action, key);
		if (!ScreenInputQueue.offer(minecraft, press)) {
			original.call(minecraft, input);
		}
	}
}
