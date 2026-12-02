package sh.rikka.client.fidelity.world;

import com.mojang.authlib.services.response.KeyPairResponse;
import java.nio.ByteBuffer;

public record KeyPairResponse1_19_0(KeyPairResponse.KeyPair keyPair, ByteBuffer publicKeySignatureV2, ByteBuffer publicKeySignature, String expiresAt, String refreshedAfter) {
}
