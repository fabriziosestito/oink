const STRIPS = 20;
const CURL = 40;
const TIME = 950;
const FADE_FROM = 0.86;
const SEAM_OVERLAP_PX = 2;

const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);

function ghost(page) {
  const copy = page.cloneNode(true);
  copy.classList.add('ghost');
  copy.inert = true;
  return copy;
}

function blank(page) {
  const copy = ghost(page);
  copy.classList.add('blank');
  return copy;
}

export async function turn({ stage, left, right, spread, forward, change }) {
  const old = { left: ghost(left), right: ghost(right) };
  change();
  const now = { left: ghost(left), right: ghost(right) };

  const sides = spread
    ? forward
      ? { front: old.right, back: now.left, under: old.left }
      : { front: now.right, back: old.left, under: old.right }
    : forward
      ? { front: old.left, back: blank(left) }
      : { front: now.left, back: blank(left), under: old.left };

  const width = left.offsetWidth;
  const leaf = document.createElement('div');
  leaf.className = 'leaf';
  leaf.style.left = spread ? `${width}px` : '0';
  const strips = bend(leaf, sides, width);

  const shadow = document.createElement('div');
  shadow.className = 'cast';
  if (sides.under) {
    sides.under.classList.add('under');
    stage.append(sides.under);
  }
  const flight = document.createElement('div');
  flight.append(leaf);
  stage.append(shadow, flight);

  const pose = (progress) => {
    const at = forward ? progress : 1 - progress;
    const lift = Math.sin(Math.PI * at);
    const root = -180 * at - CURL * 0.4 * lift;
    let angle = 0;
    strips.forEach(({ node, faces }, index) => {
      const step = index === 0 ? root : (CURL * lift) / (STRIPS - 1);
      angle += step;
      node.style.transform = `rotateY(${step}deg)`;
      const slope = Math.sin((Math.min(180, Math.abs(angle)) * Math.PI) / 180);
      faces.front.lastChild.style.opacity = slope * 0.32;
      const over = Math.abs(angle) > 90;
      faces.front.hidden = over;
      faces.back.hidden = !over;
      faces.back.lastChild.style.opacity = slope * 0.24;
    });
    shadow.style.opacity = lift * 0.6;
    if (!spread) flight.style.opacity = Math.min(1, (1 - at) / (1 - FADE_FROM));
  };

  pose(0);
  await frames(TIME, (t) => pose(ease(t)));
  stage.replaceChildren();
}

function bend(leaf, { front, back }, width) {
  const edge = (index) => Math.round((index * width) / STRIPS);
  const strips = [];
  let parent = leaf;
  for (let index = 0; index < STRIPS; index++) {
    const start = edge(index);
    const end = edge(index + 1);
    const step = end - start;
    const node = document.createElement('div');
    node.className = 'strip';
    node.style.left = index === 0 ? '0' : `${start - edge(index - 1)}px`;
    node.style.width = `${step}px`;
    const faces = {
      front: face('front', front, step, -start),
      back: face('back', back, step, end - width),
    };
    node.append(faces.front, faces.back);
    parent.append(node);
    parent = node;
    strips.push({ node, faces });
  }
  return strips;
}

function face(side, page, step, offset) {
  const node = document.createElement('div');
  node.className = `face ${side}`;
  node.style.width = `${step + SEAM_OVERLAP_PX}px`;
  node.style.transformOrigin = `${step / 2}px 50%`;
  const copy = page.cloneNode(true);
  copy.style.left = `${offset}px`;
  const shade = document.createElement('div');
  shade.className = 'shade';
  node.append(copy, shade);
  return node;
}

function frames(time, draw) {
  return new Promise((done) => {
    let start;
    const frame = (now) => {
      start ??= now;
      const t = Math.min(1, (now - start) / time);
      draw(t);
      if (t < 1) requestAnimationFrame(frame);
      else done();
    };
    requestAnimationFrame(frame);
  });
}
