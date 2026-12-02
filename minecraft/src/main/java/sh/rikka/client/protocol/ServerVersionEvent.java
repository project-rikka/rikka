package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import sh.rikka.client.core.event.Event;

public record ServerVersionEvent(ProtocolVersion previous, ProtocolVersion current) implements Event {
}
