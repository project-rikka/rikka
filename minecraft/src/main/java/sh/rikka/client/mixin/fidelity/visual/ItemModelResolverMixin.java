package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.renderer.item.ItemModelResolver;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ItemModelResolver.class)
abstract class ItemModelResolverMixin {
	private static final Identifier MISSING_MODEL = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "missing_item_model");

	@WrapOperation(
		method = "appendItemLayers",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;get(Lnet/minecraft/core/component/DataComponentType;)Ljava/lang/Object;")
	)
	private Object rikka$modellessItem(ItemStack stack, DataComponentType<?> type, Operation<Object> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2) && stack.is(Items.PETRIFIED_OAK_SLAB)) {
			return MISSING_MODEL;
		}

		return original.call(stack, type);
	}
}
