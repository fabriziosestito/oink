export function el(name, props = {}, ...children) {
  const node = document.createElement(name);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else if (key === 'html') node.innerHTML = value;
    else node.setAttribute(key, value === true ? '' : value);
  }
  node.append(...children.flat().filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

export function pieces(list) {
  return list.map((piece) => {
    let node = document.createTextNode(piece.text);
    if (piece.italic) node = el('em', {}, node);
    if (piece.bold) node = el('strong', {}, node);
    return node;
  });
}

const line = (body) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

export const icons = {
  story: line('<path d="M12 6c-2-1.6-5-2-8-2v14c3 0 6 .4 8 2 2-1.6 5-2 8-2V4c-3 0-6 .4-8 2zM12 6v14"/>'),
  picture: line('<path d="M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 4"/><circle cx="15.5" cy="9" r="1.4"/>'),
  sheet: line('<circle cx="12" cy="8" r="3.6"/><path d="M5 20c.6-4.4 3.2-6.4 7-6.4s6.4 2 7 6.4"/>'),
  map: line('<path d="M4 6l5-2 6 2 5-2v14l-5 2-6-2-5 2zM9 4v14M15 6v14"/>'),
  inventory: line('<path d="M4 11h16v8H4zM4 11c0-4 1.6-6 4-6h8c2.4 0 4 2 4 6M10.5 10h3v4h-3z"/>'),
  log: line('<path d="M7 20H5.500a2 2 0 0 1 0-4H15v2a2 2 0 0 0 4 0V5H8.500v11M11 8.500h5M11 12h5"/>'),
  book: line('<path d="M6 3.500h12v17H7.500a1.500 1.500 0 0 1 0-3H18M6 3.500v15.500M10 8h4M10 11h4"/>'),
  flask: line('<path d="M9.500 3.500h5M10.500 3.500v6L5.500 18.500c-.6 1.200 0 2 1.200 2h10.600c1.200 0 1.800-.8 1.200-2l-5-9v-6M8 15h8"/>'),
  key: line('<circle cx="8" cy="8" r="4"/><path d="M11 11l8.500 8.500M16 16l2.500-2.500M18.500 18.500l2-2"/>'),
  people: line('<circle cx="9" cy="9" r="3"/><path d="M3.500 19c.4-3.600 2.500-5.200 5.500-5.200s5.100 1.600 5.500 5.200M15 6.400a3 3 0 0 1 0 5.200M17 14.200c2 .7 3.200 2.300 3.500 4.800"/>'),
  quill: line('<path d="M20 4c-8 0-12 4-13 11l-2.500 5M7 15c5 .5 9-1.500 10.500-5.500M9 11.500l4 .5M20 4c0 2-.8 4-2.500 5.500"/>'),
  star: line('<path d="M12 3l2 7 7 2-7 2-2 7-2-7-7-2 7-2z"/>'),
  menu: line('<circle cx="12" cy="12" r="3"/><path d="M12 3.500v3M12 17.500v3M3.5 12h3M17.5 12h3M6 6l2.1 2.100M15.9 15.900L18 18M18 6l-2.1 2.100M8.1 15.900L6 18"/>'),
  back: '<svg viewBox="0 0 48 24" fill="currentColor" aria-hidden="true"><path d="M1 12c7-1.5 11-4.5 13-10 .8 4 .4 6.6-1 8.700h12c1-4 4-7 8.5-6.7-2 1-3.2 2.3-3.6 4 2.5-1.6 5.6-1.5 8.1.3-1.6.2-2.7.9-3.4 1.9 4.5-.8 8 .3 12.4 1.8-4.4 1.5-7.9 2.6-12.4 1.8.7 1 1.8 1.7 3.4 1.9-2.5 1.8-5.6 1.9-8.1.3.4 1.7 1.6 3 3.6 4-4.5.3-7.5-2.7-8.5-6.700H13c1.4 2.1 1.8 4.7 1 8.700C12 16.5 8 13.5 1 12z"/></svg>',
};

const mark = (body) => line(body).replace('1.6', '2');

export const marks = {
  die: mark('<path d="M4 4h16v16H4z"/><path d="M8.5 8.500h.01M15.5 15.500h.01M12 12h.01" stroke-width="3"/>'),
  swords: mark('<path d="M4 4l13 13M20 4L7 17M14 20l6-6M10 20l-6-6"/>'),
  item: mark('<path d="M4 8h16v12H4zM4 8l3-4h10l3 4M10 12h4"/>'),
  perk: mark('<path d="M12 3l2.7 6 6.3.6-4.8 4.2 1.5 6.200L12 16.7 6.3 20l1.5-6.200L3 9.6 9.3 9z"/>'),
  ability: mark('<path d="M12 3v18M3 12h18M6 6l12 12M18 6L6 18"/>'),
  condition: mark('<circle cx="12" cy="12" r="8.5"/><path d="M12 3.500v17M12 7h5M12 11h8M12 15h6.5"/>'),
  gain: mark('<path d="M12 20V4M5 11l7-7 7 7"/>'),
  loss: mark('<path d="M12 4v16M5 13l7 7 7-7"/>'),
  rules: mark('<path d="M12 4l8 8-8 8-8-8z"/>'),
};
