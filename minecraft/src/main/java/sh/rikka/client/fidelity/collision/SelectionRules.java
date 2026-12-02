package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.CactusBlock;
import net.minecraft.world.level.block.StairBlock;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class SelectionRules {
	private static final VoxelShape CACTUS_SELECTION = Boxes.box(0.0625F, 0.0F, 0.0625F, 0.9375F, 1.0F, 0.9375F);

	private SelectionRules() {
	}

	static void register(ShapeBook book) {
		if (book.atMost(ProtocolVersion.v1_12_2)) {
			book.add(StairBlock.class, state -> StateShapes.selection(Shapes.block()));
			book.add(CactusBlock.class, state -> StateShapes.outline(Shapes.block()).withSelection(CACTUS_SELECTION));
		}
	}
}
