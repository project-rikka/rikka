import sharp from "sharp";

const PATCH = 12;

const CHANNELS = 3;

interface Pixels {
  readonly data: Buffer;
  readonly width: number;
}

function patchColor(pixels: Pixels, left: number, top: number): number[] {
  const sums = new Array<number>(CHANNELS).fill(0);
  for (let y = top; y < top + PATCH; y++) {
    for (let x = left; x < left + PATCH; x++) {
      const offset = (y * pixels.width + x) * CHANNELS;
      for (let channel = 0; channel < CHANNELS; channel++) {
        sums[channel]! += pixels.data[offset + channel]!;
      }
    }
  }
  return sums.map((sum) => Math.round(sum / (PATCH * PATCH)));
}

export async function cornerGradient(file: string): Promise<string> {
  const { data, info } = await sharp(file)
    .removeAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  if (info.width < PATCH || info.height < PATCH) {
    throw new Error(`backdrop: ${file} is smaller than ${PATCH} px`);
  }
  const pixels = { data, width: info.width };
  const right = info.width - PATCH;
  const bottom = info.height - PATCH;
  const corners = [
    patchColor(pixels, 0, 0),
    patchColor(pixels, right, 0),
    patchColor(pixels, 0, bottom),
    patchColor(pixels, right, bottom),
  ];
  const png = await sharp(Buffer.from(corners.flat()), {
    raw: { width: 2, height: 2, channels: CHANNELS },
  })
    .png()
    .toBuffer();
  return `data:image/png;base64,${png.toString("base64")}`;
}
