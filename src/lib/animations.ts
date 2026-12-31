/** The two animations that come with the app, drawn by code. */

import { HEIGHT, WIDTH, type Loaded } from "./picture";

const FRAMES = 40;
const DELAY = 50;

type Context = OffscreenCanvasRenderingContext2D;

export interface Animation {
  name: string;
  /** Draws one frame. Frame 40 is frame 0 again. */
  draw(context: Context, frame: number): void;
}

/** A keycap seen from the front: a dark edge below a lighter top. `x` and `y` are its middle. */
function keycap(g: Context, x: number, y: number, w: number, h: number, top: string, edge: string) {
  const shape = (left: number, up: number, width: number, height: number, colour: string) => {
    g.fillStyle = colour;
    g.beginPath();
    g.roundRect(left, up, width, height, width * 0.2);
    g.fill();
  };
  shape(x - w / 2, y - h / 2, w, h, edge);
  shape(x - w * 0.42, y - h * 0.46, w * 0.84, h * 0.78, top);
}

/** Middle, size, start as a part of the way, and rounds in 40 frames. The small ones are far away and slow. */
const falling = [
  { text: "Q", x: 20, size: 20, start: 0.1, rounds: 1 },
  { text: "7", x: 62, size: 18, start: 0.55, rounds: 1 },
  { text: "X", x: 112, size: 20, start: 0.35, rounds: 1 },
  { text: "K", x: 88, size: 19, start: 0.85, rounds: 1 },
  { text: "↑", x: 38, size: 28, start: 0.7, rounds: 1 },
  { text: "A", x: 100, size: 30, start: 0.1, rounds: 1 },
  { text: "3", x: 70, size: 29, start: 0.3, rounds: 1 },
  { text: "←", x: 26, size: 40, start: 0.4, rounds: 2 },
  { text: "M", x: 106, size: 42, start: 0.75, rounds: 2 },
];

function fallingKeys(g: Context, frame: number) {
  const time = (frame % FRAMES) / FRAMES;
  const sky = g.createLinearGradient(0, 0, 0, HEIGHT);
  sky.addColorStop(0, "#0b1530");
  sky.addColorStop(1, "#1a2f66");
  g.fillStyle = sky;
  g.fillRect(0, 0, WIDTH, HEIGHT);
  g.textAlign = "center";
  g.textBaseline = "middle";
  falling.forEach(({ text, x, size, start, rounds }, i) => {
    const way = (start + time * rounds) % 1;
    const y = way * (HEIGHT + 2 * size) - size;
    const light = i % 2 === 0;
    g.save();
    // Far keys are fainter.
    g.globalAlpha = size < 25 ? 0.45 : size < 35 ? 0.75 : 1;
    g.translate(x, y);
    g.rotate(Math.sin(2 * Math.PI * (time + start)) * 0.18);
    keycap(g, 0, 0, size, size, light ? "#ffffff" : "#8db4ff", light ? "#a9b6d3" : "#4a74c9");
    g.fillStyle = "#14224a";
    g.font = `600 ${size * 0.5}px "Segoe UI", sans-serif`;
    g.fillText(text, 0, -size * 0.06);
    g.restore();
  });
}

/** Two hops of 20 frames: crouch, fly, land. Returns the height above ground and how much it is stretched. */
function hop(frame: number) {
  const t = (frame % 20) / 20;
  if (t < 0.25) return { up: 0, stretch: 1 - 0.2 * Math.sin((t / 0.25) * Math.PI) };
  if (t < 0.8) {
    const flight = (t - 0.25) / 0.55;
    return { up: 4 * flight * (1 - flight), stretch: 1 + 0.12 * Math.abs(1 - 2 * flight) * Math.sin(flight * Math.PI) };
  }
  return { up: 0, stretch: 1 - 0.14 * Math.sin(((t - 0.8) / 0.2) * Math.PI) };
}

function hoppingKey(g: Context, frame: number) {
  const now = frame % FRAMES;
  // The second hop is higher.
  const { up, stretch } = hop(now);
  const height = up * (now < 20 ? 38 : 72);
  g.fillStyle = "#ffd9a0";
  g.fillRect(0, 0, WIDTH, HEIGHT);
  g.fillStyle = "#f6b866";
  g.fillRect(0, 186, WIDTH, HEIGHT - 186);

  g.fillStyle = "rgba(110, 60, 10, 0.35)";
  g.beginPath();
  g.ellipse(WIDTH / 2, 196, 36 - height * 0.22, 6 - height * 0.04, 0, 0, 2 * Math.PI);
  g.fill();

  const h = 78 * stretch;
  const w = 78 / stretch;
  g.save();
  g.translate(WIDTH / 2, 196 - height - h / 2);
  keycap(g, 0, 0, w, h, "#ff7a5c", "#c94a30");
  g.scale(w / 78, h / 78);
  const blink = now >= 2 && now <= 4;
  g.fillStyle = "#3a1a12";
  g.strokeStyle = "#3a1a12";
  g.lineWidth = 3;
  g.lineCap = "round";
  for (const x of [-13, 13]) {
    g.beginPath();
    if (blink) {
      g.moveTo(x - 5, -12);
      g.lineTo(x + 5, -12);
      g.stroke();
      continue;
    }
    g.ellipse(x, -12, 4.5, 6.5, 0, 0, 2 * Math.PI);
    g.fill();
    g.fillStyle = "#ffffff";
    g.beginPath();
    g.arc(x + 1.5, -14.5, 1.8, 0, 2 * Math.PI);
    g.fill();
    g.fillStyle = "#3a1a12";
  }
  g.beginPath();
  // The mouth opens in the air.
  if (up > 0.3) {
    g.arc(0, 1, 7, 0, Math.PI);
    g.fill();
  } else {
    g.arc(0, -3, 9, 0.2 * Math.PI, 0.8 * Math.PI);
    g.stroke();
  }
  g.restore();
}

export const animations: Animation[] = [
  { name: "Falling keys", draw: fallingKeys },
  { name: "Hopping key", draw: hoppingKey },
];

export async function make({ draw }: Animation): Promise<Loaded> {
  const canvas = new OffscreenCanvas(WIDTH, HEIGHT);
  const context = canvas.getContext("2d")!;
  const frames: ImageBitmap[] = [];
  for (let i = 0; i < FRAMES; i++) {
    draw(context, i);
    frames.push(await createImageBitmap(canvas));
  }
  return { width: WIDTH, height: HEIGHT, frames, delays: Array(FRAMES).fill(DELAY), total: FRAMES };
}
