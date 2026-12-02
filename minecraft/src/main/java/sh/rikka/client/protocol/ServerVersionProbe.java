package sh.rikka.client.protocol;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.Optional;
import net.minecraft.network.protocol.handshake.ClientIntent;

final class ServerVersionProbe {
	private static final int TIMEOUT_MILLIS = 3_000;
	private static final int MAX_STATUS_LENGTH = Short.MAX_VALUE * 4;
	private static final int HANDSHAKE = 0x00;
	private static final int STATUS_REQUEST = 0x00;
	private static final int STATUS_RESPONSE = 0x00;

	private ServerVersionProbe() {
	}

	static Optional<ProtocolVersion> probe(InetSocketAddress address) {
		try (Socket socket = new Socket()) {
			socket.connect(address, TIMEOUT_MILLIS);
			socket.setSoTimeout(TIMEOUT_MILLIS);
			socket.setTcpNoDelay(true);
			DataOutputStream output = new DataOutputStream(socket.getOutputStream());
			ByteArrayOutputStream handshake = new ByteArrayOutputStream();
			DataOutputStream body = new DataOutputStream(handshake);
			writeVarInt(body, HANDSHAKE);
			writeVarInt(body, ProtocolTranslator.NATIVE.getOriginalVersion());
			writeString(body, address.getHostString());
			body.writeShort(address.getPort());
			writeVarInt(body, ClientIntent.STATUS.id());
			writeVarInt(output, handshake.size());
			output.write(handshake.toByteArray());
			writeVarInt(output, 1);
			writeVarInt(output, STATUS_REQUEST);
			output.flush();

			DataInputStream input = new DataInputStream(socket.getInputStream());
			if (readVarInt(input) <= 0 || readVarInt(input) != STATUS_RESPONSE) {
				return Optional.empty();
			}
			JsonObject status = JsonParser.parseString(readString(input)).getAsJsonObject();
			JsonObject version = status.getAsJsonObject("version");
			if (version == null || !version.has("protocol")) {
				return Optional.empty();
			}
			return resolve(version.get("protocol").getAsInt(), version.has("name") ? version.get("name").getAsString() : "");
		} catch (IOException | RuntimeException failure) {
			return Optional.empty();
		}
	}

	static Optional<ProtocolVersion> resolve(int protocol, String name) {
		if (protocol == ProtocolTranslator.NATIVE.getOriginalVersion()) {
			return Optional.of(ProtocolTranslator.NATIVE);
		}
		if (ProtocolVersion.isRegistered(protocol)) {
			ProtocolVersion version = ProtocolVersion.getProtocol(protocol);
			return ProtocolTranslator.isSupported(version) ? Optional.of(version) : Optional.empty();
		}
		for (ProtocolVersion version : ProtocolTranslator.supportedVersions()) {
			for (String included : version.getIncludedVersions()) {
				if (name.contains(included)) {
					return Optional.of(version);
				}
			}
		}
		return Optional.empty();
	}

	private static int readVarInt(DataInputStream input) throws IOException {
		int value = 0;
		int position = 0;
		byte current;
		do {
			current = input.readByte();
			value |= (current & 0x7F) << position++ * 7;
			if (position > 5) {
				throw new IOException("VarInt too big");
			}
		} while ((current & 0x80) != 0);
		return value;
	}

	private static String readString(DataInputStream input) throws IOException {
		int length = readVarInt(input);
		if (length < 0 || length > MAX_STATUS_LENGTH) {
			throw new IOException("status of " + length + " bytes");
		}
		byte[] bytes = new byte[length];
		input.readFully(bytes);
		return new String(bytes, StandardCharsets.UTF_8);
	}

	private static void writeVarInt(DataOutputStream output, int value) throws IOException {
		while ((value & ~0x7F) != 0) {
			output.writeByte(value & 0x7F | 0x80);
			value >>>= 7;
		}
		output.writeByte(value);
	}

	private static void writeString(DataOutputStream output, String value) throws IOException {
		byte[] bytes = value.getBytes(StandardCharsets.UTF_8);
		writeVarInt(output, bytes.length);
		output.write(bytes);
	}
}
