package sh.rikka.client.mixin.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.nbt.CompoundTag;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.protocol.VersionChoice;

@Mixin(ServerData.class)
abstract class ServerDataMixin implements ServerVersionPin {
	@Unique
	private static final String VERSION_TAG = "rikka_version";

	@Unique
	private @Nullable VersionChoice rikka$choice;

	@Unique
	private @Nullable ProtocolVersion rikka$advertised;

	@Inject(method = "write", at = @At("RETURN"))
	private void rikka$writeVersion(CallbackInfoReturnable<CompoundTag> callback) {
		if (this.rikka$choice != null) {
			callback.getReturnValue().putString(VERSION_TAG, this.rikka$choice.serialize());
		}
	}

	@Inject(method = "read", at = @At("RETURN"))
	private static void rikka$readVersion(CompoundTag tag, CallbackInfoReturnable<ServerData> callback) {
		tag.getString(VERSION_TAG).ifPresent(choice -> ((ServerVersionPin) callback.getReturnValue()).rikka$setChoice(VersionChoice.parse(choice)));
	}

	@Inject(method = "copyNameIconFrom", at = @At("RETURN"))
	private void rikka$copyVersion(ServerData other, CallbackInfo callback) {
		this.rikka$choice = ((ServerVersionPin) other).rikka$choice();
	}

	@Override
	public @Nullable VersionChoice rikka$choice() {
		return this.rikka$choice;
	}

	@Override
	public void rikka$setChoice(@Nullable VersionChoice choice) {
		this.rikka$choice = choice;
	}

	@Override
	public @Nullable ProtocolVersion rikka$advertised() {
		return this.rikka$advertised;
	}

	@Override
	public void rikka$setAdvertised(@Nullable ProtocolVersion version) {
		this.rikka$advertised = version;
	}
}
