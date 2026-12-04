package sh.rikka.client.render.entity;

import java.util.Arrays;
import net.minecraft.client.model.geom.ModelPart;
import org.joml.Vector3fc;

public final class CubeMesh {
	public static final int NORMAL_DIRECTIONS = 6;
	private static final int VERTICES_PER_QUAD = 4;
	private static final int POSITIVE_ZERO = Float.floatToRawIntBits(0.0F);

	private final float[] corners;
	private final int cornerCount;
	private final int[] polygonSizes;
	private final int[] polygonDirections;
	private final int[] vertexCorners;
	private final float[] vertexU;
	private final float[] vertexV;
	private final long[] vertexUv;

	private CubeMesh(float[] corners, int cornerCount, int[] polygonSizes, int[] polygonDirections, int[] vertexCorners, float[] vertexU, float[] vertexV) {
		this.corners = corners;
		this.cornerCount = cornerCount;
		this.polygonSizes = polygonSizes;
		this.polygonDirections = polygonDirections;
		this.vertexCorners = vertexCorners;
		this.vertexU = vertexU;
		this.vertexV = vertexV;
		this.vertexUv = new long[vertexU.length];
		for (int vertex = 0; vertex < vertexU.length; vertex++) {
			this.vertexUv[vertex] = VertexWords.pair(vertexU[vertex], vertexV[vertex]);
		}
	}

	public static CubeMesh of(ModelPart.Polygon[] polygons) {
		int[] polygonSizes = new int[polygons.length];
		int[] polygonDirections = new int[polygons.length];
		int vertexCount = 0;
		for (int polygonIndex = 0; polygonIndex < polygons.length; polygonIndex++) {
			polygonSizes[polygonIndex] = polygons[polygonIndex].vertices().length;
			polygonDirections[polygonIndex] = direction(polygons[polygonIndex].normal());
			vertexCount += polygonSizes[polygonIndex];
		}
		float[] positions = new float[vertexCount * 3];
		float[] vertexU = new float[vertexCount];
		float[] vertexV = new float[vertexCount];
		int index = 0;
		for (ModelPart.Polygon polygon : polygons) {
			for (ModelPart.Vertex vertex : polygon.vertices()) {
				positions[index * 3] = vertex.worldX();
				positions[index * 3 + 1] = vertex.worldY();
				positions[index * 3 + 2] = vertex.worldZ();
				vertexU[index] = vertex.u();
				vertexV[index] = vertex.v();
				index++;
			}
		}
		return build(positions, vertexU, vertexV, polygonSizes, polygonDirections);
	}

	public static CubeMesh ofQuads(float[] positions, float[] vertexU, float[] vertexV, int[] quadDirections) {
		int[] polygonSizes = new int[quadDirections.length];
		Arrays.fill(polygonSizes, VERTICES_PER_QUAD);
		return build(positions, vertexU, vertexV, polygonSizes, quadDirections);
	}

	private static CubeMesh build(float[] positions, float[] vertexU, float[] vertexV, int[] polygonSizes, int[] polygonDirections) {
		int vertexCount = vertexU.length;
		int[] vertexCorners = new int[vertexCount];
		float[] corners = new float[vertexCount * 3];
		int[] table = new int[Integer.highestOneBit(Math.max(vertexCount, 1) * 2 - 1) << 1];
		int mask = table.length - 1;
		int cornerCount = 0;
		for (int vertex = 0; vertex < vertexCount; vertex++) {
			int offset = vertex * 3;
			int xBits = Float.floatToRawIntBits(positions[offset]);
			int yBits = Float.floatToRawIntBits(positions[offset + 1]);
			int zBits = Float.floatToRawIntBits(positions[offset + 2]);
			int slot = hash(xBits, yBits, zBits) & mask;
			int corner = table[slot] - 1;
			while (corner >= 0 && !isCorner(corners, corner, xBits, yBits, zBits)) {
				slot = (slot + 1) & mask;
				corner = table[slot] - 1;
			}
			if (corner < 0) {
				corner = cornerCount++;
				table[slot] = corner + 1;
				corners[corner * 3] = positions[offset];
				corners[corner * 3 + 1] = positions[offset + 1];
				corners[corner * 3 + 2] = positions[offset + 2];
			}
			vertexCorners[vertex] = corner;
		}
		return new CubeMesh(Arrays.copyOf(corners, cornerCount * 3), cornerCount, polygonSizes, polygonDirections, vertexCorners, vertexU, vertexV);
	}

	private static int hash(int xBits, int yBits, int zBits) {
		int hash = xBits * 0x9E3779B1 ^ yBits * 0x85EBCA6B ^ zBits * 0xC2B2AE35;
		return hash ^ hash >>> 15;
	}

	private static boolean isCorner(float[] corners, int corner, int xBits, int yBits, int zBits) {
		int offset = corner * 3;
		return Float.floatToRawIntBits(corners[offset]) == xBits
			&& Float.floatToRawIntBits(corners[offset + 1]) == yBits
			&& Float.floatToRawIntBits(corners[offset + 2]) == zBits;
	}

	public static int normalDirection(int axis, boolean negative) {
		return axis * 2 + (negative ? 1 : 0);
	}

	private static int direction(Vector3fc normal) {
		float[] components = {normal.x(), normal.y(), normal.z()};
		for (int axis = 0; axis < 3; axis++) {
			if (isAxisNormal(components, axis)) {
				return normalDirection(axis, components[axis] < 0.0F);
			}
		}
		throw new IllegalStateException("model polygon normal is not a unit axis: " + normal);
	}

	private static boolean isAxisNormal(float[] components, int axis) {
		for (int other = 0; other < 3; other++) {
			boolean matches = other == axis
				? components[other] == 1.0F || components[other] == -1.0F
				: Float.floatToRawIntBits(components[other]) == POSITIVE_ZERO;
			if (!matches) {
				return false;
			}
		}
		return true;
	}

	public float[] corners() {
		return this.corners;
	}

	public int cornerCount() {
		return this.cornerCount;
	}

	public int[] polygonSizes() {
		return this.polygonSizes;
	}

	public int[] polygonDirections() {
		return this.polygonDirections;
	}

	public int[] vertexCorners() {
		return this.vertexCorners;
	}

	public float[] vertexU() {
		return this.vertexU;
	}

	public float[] vertexV() {
		return this.vertexV;
	}

	public long[] vertexUv() {
		return this.vertexUv;
	}

	public int vertexCount() {
		return this.vertexCorners.length;
	}
}
