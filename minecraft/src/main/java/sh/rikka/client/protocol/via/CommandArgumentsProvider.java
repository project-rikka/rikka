package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.minecraft.signature.SignableCommandArgumentsProvider;
import com.viaversion.viaversion.util.Pair;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.chat.SignableCommand;

final class CommandArgumentsProvider extends SignableCommandArgumentsProvider {
	@Override
	public List<Pair<String, String>> getSignableArguments(String command) {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		if (listener == null) {
			return List.of();
		}
		return SignableCommand.of(listener.getCommands().parse(command, listener.getSuggestionsProvider()))
			.arguments()
			.stream()
			.map(argument -> new Pair<>(argument.name(), argument.value()))
			.toList();
	}
}
