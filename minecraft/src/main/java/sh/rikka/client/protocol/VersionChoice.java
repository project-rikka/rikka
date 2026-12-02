package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;

public sealed interface VersionChoice {
	VersionChoice AUTO = new Auto();

	String AUTO_NAME = "auto";

	String serialize();

	static VersionChoice fixed(ProtocolVersion version) {
		return new Fixed(version);
	}

	static VersionChoice parse(String serialized) {
		if (serialized.isEmpty() || serialized.equals(AUTO_NAME)) {
			return AUTO;
		}
		return ProtocolTranslator.supportedVersions().stream()
			.filter(version -> version.getName().equals(serialized))
			.<VersionChoice>map(Fixed::new)
			.findFirst()
			.orElse(AUTO);
	}

	record Auto() implements VersionChoice {
		@Override
		public String serialize() {
			return AUTO_NAME;
		}
	}

	record Fixed(ProtocolVersion version) implements VersionChoice {
		@Override
		public String serialize() {
			return this.version.getName();
		}
	}
}
