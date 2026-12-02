package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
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

	@Inject(method = "lambda$registerPackets$0", at = @At("HEAD"), cancellable = true)
	private void rikka$openLargeContainer(PacketWrapper wrapper, CallbackInfo callback) {
		int windowId = wrapper.passthrough(Types.UNSIGNED_BYTE);
		String type = wrapper.passthrough(Types.STRING);
		String title = wrapper.passthrough(Types.COMPONENT).toString();
		int slots = wrapper.passthrough(Types.UNSIGNED_BYTE);
		if (LargeContainers.isLarge(type, slots)) {
			LargeContainers.open(windowId, slots, title);
			wrapper.cancel();
			callback.cancel();
		} else {
			wrapper.resetReader();
		}
	}
}
