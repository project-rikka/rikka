package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.protocol.packet.ClientboundPacketType;
import com.viaversion.viaversion.api.protocol.remapper.PacketHandler;
import com.viaversion.viaversion.api.type.Type;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.packet.ClientboundPackets1_13;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.packet.ServerboundPackets1_13;
import com.viaversion.viaversion.protocols.v1_13_2to1_14.Protocol1_13_2To1_14;
import com.viaversion.viaversion.protocols.v1_13_2to1_14.packet.ServerboundPackets1_14;
import com.viaversion.viaversion.protocols.v1_13_2to1_14.rewriter.ItemPacketRewriter1_14;
import com.viaversion.viaversion.rewriter.ItemRewriter;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.LargeContainers;

@Mixin(value = ItemPacketRewriter1_14.class, remap = false)
abstract class ItemPacketRewriter1_14Mixin extends ItemRewriter<ClientboundPackets1_13, ServerboundPackets1_14, Protocol1_13_2To1_14> {
	ItemPacketRewriter1_14Mixin(Protocol1_13_2To1_14 protocol, Type<Item> itemType, Type<Item[]> itemArrayType) {
		super(protocol, itemType, itemArrayType);
	}

	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$selectTradeWithoutResync(CallbackInfo callback) {
		this.protocol.registerServerbound(ServerboundPackets1_14.SELECT_TRADE, ServerboundPackets1_13.SELECT_TRADE, null, true);
	}

	@WrapOperation(
		method = "registerPackets",
		at = @At(
			value = "INVOKE",
			target = "Lcom/viaversion/viaversion/protocols/v1_13_2to1_14/Protocol1_13_2To1_14;registerClientbound(Lcom/viaversion/viaversion/api/protocol/packet/ClientboundPacketType;Lcom/viaversion/viaversion/api/protocol/packet/ClientboundPacketType;Lcom/viaversion/viaversion/api/protocol/remapper/PacketHandler;)V"
		)
	)
	private void rikka$openLargeContainer(
		Protocol1_13_2To1_14 protocol, ClientboundPacketType type, ClientboundPacketType mapped, PacketHandler handler, Operation<Void> original
	) {
		original.call(protocol, type, mapped, (PacketHandler) wrapper -> {
			int windowId = wrapper.passthrough(Types.UNSIGNED_BYTE);
			String containerType = wrapper.passthrough(Types.STRING);
			String title = wrapper.passthrough(Types.COMPONENT).toString();
			int slots = wrapper.passthrough(Types.UNSIGNED_BYTE);
			if (LargeContainers.isLarge(containerType, slots)) {
				LargeContainers.open(windowId, slots, title);
				wrapper.cancel();
				return;
			}
			wrapper.resetReader();
			handler.handle(wrapper);
		});
	}
}
