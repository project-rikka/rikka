package sh.rikka.client.mixin.fidelity.visual;

import com.google.common.collect.ImmutableMap;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.model.geom.LayerDefinitions;
import net.minecraft.client.model.geom.ModelLayerLocation;
import net.minecraft.client.model.geom.builders.LayerDefinition;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyBoatModel;

@Mixin(LayerDefinitions.class)
abstract class LayerDefinitionsMixin {
	@WrapOperation(
		method = "createRoots",
		at = @At(value = "INVOKE", target = "Lcom/google/common/collect/ImmutableMap$Builder;build()Lcom/google/common/collect/ImmutableMap;")
	)
	private static ImmutableMap<ModelLayerLocation, LayerDefinition> rikka$addLegacyBoat(
		ImmutableMap.Builder<ModelLayerLocation, LayerDefinition> builder, Operation<ImmutableMap<ModelLayerLocation, LayerDefinition>> original
	) {
		builder.put(LegacyBoatModel.LAYER, LegacyBoatModel.createLayer());
		return original.call(builder);
	}
}
