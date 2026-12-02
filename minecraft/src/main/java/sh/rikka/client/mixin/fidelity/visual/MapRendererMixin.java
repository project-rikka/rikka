package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.MapRenderer;
import net.minecraft.client.renderer.state.MapRenderState;
import net.minecraft.util.Mth;
import net.minecraft.world.level.saveddata.maps.MapDecoration;
import net.minecraft.world.level.saveddata.maps.MapDecorationType;
import net.minecraft.world.level.saveddata.maps.MapDecorationTypes;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MapRenderer.class)
abstract class MapRendererMixin {
	@WrapOperation(
		method = "extractRenderState",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/renderer/MapRenderer;extractDecorationRenderState(Lnet/minecraft/world/level/saveddata/maps/MapDecoration;)Lnet/minecraft/client/renderer/state/MapRenderState$MapDecorationRenderState;"
		)
	)
	private MapRenderState.MapDecorationRenderState rikka$rotateOffMapPlayers(
		MapRenderer renderer,
		MapDecoration decoration,
		Operation<MapRenderState.MapDecorationRenderState> original,
		@Local(argsOnly = true) MapItemSavedData data
	) {
		MapRenderState.MapDecorationRenderState state = original.call(renderer, decoration);
		LocalPlayer player = Minecraft.getInstance().player;
		if (player != null && ServerVersion.atMost(ProtocolVersion.v26_2) && rikka$isOffMapPlayer(decoration)) {
			state.rot = ((MapItemSavedDataInvoker) data).rikka$calculateRotation(player.level(), Mth.wrapDegrees(player.getYRot()));
		}

		return state;
	}

	@Unique
	private static boolean rikka$isOffMapPlayer(MapDecoration decoration) {
		MapDecorationType type = decoration.type().value();
		return type == MapDecorationTypes.PLAYER_OFF_MAP.value() || type == MapDecorationTypes.PLAYER_OFF_LIMITS.value();
	}
}
