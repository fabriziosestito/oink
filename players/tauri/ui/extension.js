import { el } from './dom.js';

export function extensionPage(page, { pictures, send }) {
  const actionable = (action, selected) =>
    action ? { 'data-action': action, 'aria-pressed': selected === undefined ? null : String(selected), onclick: () => send(action) } : {};

  const draw = (part) => parts[part.type](part);

  const parts = {
    heading: ({ text }) => el('h3', {}, text),
    text: ({ text, dim }) => el('p', { class: dim ? 'dim' : '' }, text),
    button: ({ label, action }) => el('button', { class: 'act', ...actionable(action) }, label),
    bar: ({ label, value, max }) =>
      el('div', { class: 'bar' }, el('span', {}, label), el('div', { class: 'life' }, el('div', { style: `width:${max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0}%` })), el('small', {}, `${value} / ${max}`)),
    picture: ({ image, alt }) => drawing(image, alt) ?? el('p', { class: 'dim' }, `[ ${alt || image} ]`),
    list: ({ entries }) =>
      el('ul', { class: 'entries' }, entries.map(({ label, detail, action, selected }) => el('li', {}, el(action ? 'button' : 'div', { class: selected ? 'selected' : '', ...actionable(action, selected) }, el('span', {}, label), detail ? el('small', {}, detail) : null)))),
    row: ({ children }) => el('div', { class: 'row' }, children.map((child) => el('div', { style: room(breadth(child)) }, draw(child)))),
    column: ({ children }) => el('div', { class: 'column' }, children.map(draw)),
    board: ({ columns, rows, pieces }) => el('div', { class: 'board', style: `--columns:${columns};--rows:${rows}` }, pieces.map((it, index) => piece(it, pieces.slice(0, index).some((below) => overlap(it, below))))),
  };

  const drawing = (name, alt) => {
    const image = pictures[name];
    return image ? el('img', { class: image.printed ? 'printed' : '', src: image.url, alt, decoding: 'sync', draggable: 'false' }) : null;
  };

  const piece = ({ x, y, width, height, label, image, action, selected, dim }, over) =>
    el(
      action ? 'button' : 'div',
      {
        class: `piece ${over ? 'over' : ''} ${dim ? 'dim' : ''} ${selected ? 'selected' : ''} ${label.length === 1 && height > 1 ? 'sign' : ''}`,
        style: `grid-area:${y + 1} / ${x + 1} / span ${height} / span ${width}`,
        title: label,
        ...actionable(action, selected),
      },
      (image && drawing(image, label)) || el('span', {}, label),
    );

  return el('div', { class: 'extension' }, draw(page));
}

const overlap = (a, b) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

const NARROWEST_CELL = 25;
const BAR_COLUMNS = 6;

const room = (columns) => (columns ? `flex:${columns} 1 ${columns * NARROWEST_CELL}px` : '');

function breadth(part) {
  if (part.type === 'board') return part.columns;
  if (part.type === 'bar') return BAR_COLUMNS;
  return Math.max(0, ...(part.children ?? []).map(breadth));
}

export function picturesOf(part) {
  return [part.image, ...[...(part.children ?? []), ...(part.pieces ?? [])].flatMap(picturesOf)].filter(Boolean);
}
