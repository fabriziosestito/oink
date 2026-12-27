const LETTERS_PER_SECOND = 90;
const LONGEST_SECONDS = 5;
const HIDDEN_UNTIL_TYPED = 'li, h1, h2, h3, .prompt, .fight, .item, .group, .ribbon, .map, figure, .logo';

export function typeOut(flow) {
  for (const block of flow.querySelectorAll(HIDDEN_UNTIL_TYPED)) block.classList.add('untyped');
  const lines = textNodes(flow).map((node) => {
    const rest = document.createElement('span');
    rest.className = 'untyped';
    const shown = document.createTextNode('');
    node.replaceWith(shown, rest);
    rest.append(node);
    return { shown, rest, node, text: node.data };
  });
  const letters = lines.reduce((sum, { text }) => sum + text.length, 0);
  const speed = Math.max(LETTERS_PER_SECOND, letters / LONGEST_SECONDS);
  const cursor = document.createElement('span');
  cursor.className = 'cursor';

  let typed = 0;
  let line = 0;
  let start;
  let frame = requestAnimationFrame(tick);

  function tick(now) {
    start ??= now;
    type(Math.floor(((now - start) / 1000) * speed) - typed);
    if (line < lines.length) frame = requestAnimationFrame(tick);
    else finish();
  }

  function type(count) {
    while (count > 0 && line < lines.length) {
      const { shown, rest, node, text } = lines[line];
      if (shown.length === 0) reveal(rest);
      const next = Math.min(text.length, shown.length + count);
      count -= next - shown.length;
      typed += next - shown.length;
      shown.data = text.slice(0, next);
      node.data = text.slice(next);
      rest.before(cursor);
      if (next === text.length) line += 1;
    }
  }

  function reveal(typing) {
    for (const block of flow.querySelectorAll('.untyped:not(span)')) {
      const later = block.compareDocumentPosition(typing) & Node.DOCUMENT_POSITION_PRECEDING;
      if (!later) block.classList.remove('untyped');
    }
  }

  function finish() {
    cancelAnimationFrame(frame);
    for (const { shown, rest, text } of lines) {
      shown.data = text;
      rest.remove();
    }
    for (const block of flow.querySelectorAll('.untyped')) block.classList.remove('untyped');
    cursor.remove();
  }

  return finish;
}

function textNodes(flow) {
  const walker = document.createTreeWalker(flow, NodeFilter.SHOW_TEXT);
  const nodes = [];
  while (walker.nextNode()) if (walker.currentNode.data.trim()) nodes.push(walker.currentNode);
  return nodes;
}
