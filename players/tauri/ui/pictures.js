import { call } from './host.js';

const LARGEST = 1600;
const SCREEN_LARGEST = 400;
const SCREEN_BRIGHTNESS = 0.82;
const GAME = 'game ';
const cache = new Map();

export function forgetGame() {
  const old = [...cache].filter(([key]) => key.startsWith(GAME));
  for (const [key] of old) cache.delete(key);
  return () => {
    for (const [, picture] of old) picture.then(({ url }) => URL.revokeObjectURL(url)).catch(() => {});
  };
}

export function gamePicture(name, style) {
  return cached(`${GAME}${name}`, style, async () => decode(new Blob([await call('picture', { name })])));
}

export function ownPicture(url, style) {
  return cached(`own ${url}`, style, () => loaded(url));
}

function cached(source, style, read) {
  const key = `${source} ${JSON.stringify(style)}`;
  if (!cache.has(key)) {
    const loading = read().then((image) => draw(image, style));
    loading.catch(() => cache.delete(key));
    cache.set(key, loading);
  }
  return cache.get(key);
}

async function draw(source, { tone, ink, phosphor }) {
  const most = phosphor ? SCREEN_LARGEST : tone === 'ink' ? LARGEST / 2 : LARGEST;
  const scale = Math.min(1, most / Math.max(source.naturalWidth, source.naturalHeight));
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(source.naturalWidth * scale);
  canvas.height = Math.round(source.naturalHeight * scale);
  const context = canvas.getContext('2d', { willReadFrequently: true });
  context.imageSmoothingQuality = 'high';
  context.drawImage(source, 0, 0, canvas.width, canvas.height);
  const image = context.getImageData(0, 0, canvas.width, canvas.height);
  const printed = Boolean(phosphor) || tone !== 'colour' || isGrey(image.data);
  if (printed) {
    const grey = greys(image.data);
    if (phosphor) glow(image.data, grey, canvas, phosphor, tone);
    else print(image.data, grey, canvas, ink, tone);
    context.putImageData(image, 0, 0);
  }
  const blob = await new Promise((done) => canvas.toBlob(done, 'image/png'));
  return { url: URL.createObjectURL(blob), width: canvas.width, height: canvas.height, printed };
}

function print(data, grey, { width, height }, ink, tone) {
  for (let i = 0; i < grey.length; i++) grey[i] = 255 - ((255 - grey[i]) * data[i * 4 + 3]) / 255;
  if (tone === 'ink') atkinsonDither(grey, width, height, 2);
  for (let i = 0; i < grey.length; i++) data.set([...ink, 255 - grey[i]], i * 4);
}

function glow(data, grey, { width, height }, phosphor, tone) {
  for (let i = 0; i < grey.length; i++) grey[i] = (grey[i] * data[i * 4 + 3]) / 255;
  atkinsonDither(grey, width, height, tone === 'ink' ? 2 : 4);
  for (let i = 0; i < grey.length; i++) data.set([...phosphor, grey[i] * SCREEN_BRIGHTNESS], i * 4);
}

async function decode(blob) {
  const url = URL.createObjectURL(blob);
  try {
    return await loaded(url);
  } finally {
    URL.revokeObjectURL(url);
  }
}

async function loaded(url) {
  const image = new Image();
  image.src = url;
  await image.decode();
  return image;
}

function isGrey(data) {
  for (let i = 0; i < data.length; i += 4 * 97) {
    const spread = Math.max(data[i], data[i + 1], data[i + 2]) - Math.min(data[i], data[i + 1], data[i + 2]);
    if (spread > 12) return false;
  }
  return true;
}

function greys(data) {
  const grey = new Float32Array(data.length / 4);
  for (let i = 0; i < grey.length; i++) {
    grey[i] = data[i * 4] * 0.299 + data[i * 4 + 1] * 0.587 + data[i * 4 + 2] * 0.114;
  }
  return grey;
}

function atkinsonDither(grey, width, height, levels) {
  const step = 255 / (levels - 1);
  const spread = [[1, 0], [2, 0], [-1, 1], [0, 1], [1, 1], [0, 2]];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const at = y * width + x;
      const value = Math.max(0, Math.min(255, Math.round(grey[at] / step) * step));
      const error = (grey[at] - value) / 8;
      grey[at] = value;
      for (const [dx, dy] of spread) {
        if (x + dx >= 0 && x + dx < width && y + dy < height) grey[at + dy * width + dx] += error;
      }
    }
  }
}
