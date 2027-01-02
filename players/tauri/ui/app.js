import { call, listen } from './host.js';
import { el, icons, marks, pieces } from './dom.js';
import { extensionPage, picturesOf } from './extension.js';
import { forgetGame, gamePicture, ownPicture } from './pictures.js';
import { animated, change, choices, settings } from './settings.js';
import { phosphors, SEPIA, themes } from './themes.js';
import { turn } from './turn.js';
import { typeOut } from './typing.js';

const $ = (selector) => document.querySelector(selector);
const book = $('#book');
const left = $('.page.left');
const right = $('.page.right');
const menu = $('#menu');
const DROP_CAP_MIN_LENGTH = 90;
const PANELS = { sheet: 'Sheet', map: 'Map', inventory: 'Inventory', log: 'Log' };

const state = {
  platform: 'desktop',
  shelf: null,
  page: null,
  pictures: {},
  logo: 'logo.png',
  finishTyping: () => {},
  chosenPanel: null,
  pickingChoiceIndex: null,
  at: { left: 0, right: 0 },
  count: { left: 1, right: 1 },
  spread: true,
  busy: false,
  waitingGame: null,
  themeLoad: null,
};

const theme = () => themes[settings.look];

const pictureTone = () => {
  if (settings.look === 'pencil') return settings.pencilPictures;
  return offered('pictures', choices.pictures.options).some(([value]) => value === settings.pictures) ? settings.pictures : 'grey';
};

const shownValue = (name) => (name === 'pictures' ? pictureTone() : settings[name]);

const offered = (name, options) => Object.entries(options).filter(([value]) => !(theme().monochrome && name === 'pictures' && ['colour', 'sepia'].includes(value)));

const pictureStyle = () => ({
  tone: pictureTone(),
  ink: pictureTone() === 'sepia' ? SEPIA : theme().ink,
  phosphor: theme().monochrome ? phosphors[settings.phosphor] : null,
});

function layout() {
  const { innerWidth: width, innerHeight: height } = window;
  const roomy = width >= 700 && height >= 480;
  state.spread = settings.pages === 'two' || (settings.pages === 'auto' && roomy && width > height * 1.15);
  const full = theme().fullWindow || (!roomy && !theme().framed);
  const [across, down] = full ? [width, height] : [width * (1 - theme().sideRoom) - theme().margin[0], height - theme().margin[1]];
  const sheets = state.spread ? 2 : 1;
  const pageWidth = Math.floor(full ? across / sheets : Math.min(across / sheets, down * 0.76));
  const pageHeight = Math.floor(full ? down : Math.min(down, pageWidth * (theme().framed ? 2.2 : 1.5)));
  const scale = [0.86, 1, 1.18, 1.4][settings.size - 1];
  const text = Math.max(15, Math.min(23, 9.5 + pageWidth / 52, 8 + pageHeight / 58)) * scale * theme().textScale;
  const root = document.documentElement;
  root.dataset.look = settings.look;
  root.dataset.paper = settings.paper;
  root.style.setProperty('--phosphor', phosphors[settings.phosphor].join(' '));
  root.dataset.pages = state.spread ? 'two' : 'one';
  root.dataset.full = full;
  root.style.setProperty('--pw', `${pageWidth}px`);
  root.style.setProperty('--side', `${Math.floor((width - pageWidth * sheets) / 2)}px`);
  root.style.setProperty('--ph', `${pageHeight}px`);
  root.style.setProperty('--text', `${text.toFixed(2)}px`);
}

function measurePages(side) {
  const view = (side === 'left' ? left : right).querySelector('.view');
  const flow = view.firstElementChild;
  const width = flow.clientWidth;
  view.scrollLeft = 0;
  flow.style.setProperty('--vh', `${flow.clientHeight}px`);
  flow.style.columnWidth = `${width}px`;
  flow.style.transform = '';
  const gap = parseFloat(getComputedStyle(flow).columnGap);
  state.count[side] = Math.max(1, Math.round((flow.scrollWidth + gap) / (width + gap)));
  state.at[side] = Math.min(state.at[side], state.count[side] - 1);
  flow.style.transform = `translateX(${-state.at[side] * (width + gap)}px)`;
}

function fill(page, { head = [], body = [], foot = [], kind = '' }) {
  page.dataset.kind = kind;
  page.querySelector('header').replaceChildren(...head);
  page.querySelector('.flow').replaceChildren(...body.flat().filter(Boolean));
  page.querySelector('footer').replaceChildren(...foot.flat().filter(Boolean));
}

function paint() {
  state.finishTyping();
  if (state.page) paintGame();
  else paintShelf();
}

function paintSide(side, content) {
  const page = side === 'left' ? left : right;
  fill(page, content);
  measurePages(side);
  dropPromptAloneOnPage(side, page.querySelector('.prompt'));
  if (state.count[side] > 1) addArrows(side, page.querySelector('footer'));
}

function dropPromptAloneOnPage(side, prompt) {
  if (!prompt || state.count[side] === 1) return;
  const flow = prompt.parentElement;
  const pages = state.count[side];
  prompt.remove();
  measurePages(side);
  if (state.count[side] < pages) return;
  flow.append(prompt);
  measurePages(side);
}

function addArrows(side, footer) {
  const unmeasured = arrows(side);
  footer.append(unmeasured);
  measurePages(side);
  unmeasured.replaceWith(arrows(side));
}

function paintGame() {
  const { page } = state;
  const open = panelShown();
  const story = {
    kind: 'story',
    head: running(page.top, page.title),
    body: storyBody(),
    foot: [values(page.bottom), state.spread ? null : tabs()],
  };
  if (state.spread) {
    paintSide('left', story);
    paintSide('right', { ...panel(open), head: [menuButton()], foot: [tabs()] });
  } else if (open) {
    paintSide('left', { ...panel(open), foot: [tabs()] });
  } else {
    paintSide('left', story);
  }
}

function panelShown() {
  if (state.chosenPanel || !state.spread) return state.chosenPanel;
  if (state.page.picture) return 'picture';
  const offered = state.page.buttons;
  if (state.page.map && offered.includes('map')) return 'map';
  return offered.find((name) => titleOf(name)) ?? 'sheet';
}

const titleOf = (name) => state.page.pages[name]?.title ?? PANELS[name];

function running(list, title) {
  const shown = values(list);
  return [el('span', { class: 'title' }, title), shown, state.spread ? null : menuButton()].filter(Boolean);
}

function values(list) {
  if (!list.length) return null;
  return el(
    'div',
    { class: 'values' },
    list.map(({ label, value }) => el('span', {}, el('b', {}, label), ` ${value}`)),
  );
}

function menuButton() {
  return el('button', { class: 'medal gear', 'aria-label': 'Menu', title: 'Menu', html: icons.menu, onclick: openMenu });
}

function tabs() {
  const { page } = state;
  const names = page.buttons.filter(titleOf);
  const shown = panelShown() ?? 'story';
  const first = state.spread ? (page.picture ? [['picture', 'Picture']] : []) : [['story', 'Story']];
  return el(
    'nav',
    { class: 'tabs' },
    [...first, ...names.map((name) => [name, titleOf(name)])].map(([name, label]) =>
      el('button', {
        class: 'medal',
        'aria-label': label,
        title: label,
        'aria-pressed': String(name === shown),
        html: icons[page.pages[name]?.icon ?? name],
        onclick: () => showPanel(name),
      }),
    ),
  );
}

function arrows(side) {
  const at = state.at[side];
  const button = (step, label, hidden) =>
    el('button', { class: `arrow ${step > 0 ? 'next' : ''}`, 'aria-label': label, disabled: hidden, html: icons.back, onclick: () => flip(side, step) });
  return el(
    'div',
    { class: 'arrows' },
    button(-1, 'Previous page', at === 0),
    el('span', {}, `${at + 1} / ${state.count[side]}`),
    button(1, 'Next page', at === state.count[side] - 1),
  );
}

function storyBody() {
  const { page } = state;
  const body = [];
  if (page.speaker) body.push(el('h2', {}, page.speaker));
  if (!state.spread && page.picture) body.push(figure(page.picture.name, page.picture.alt, page.picture.place));
  if (page.missing_picture_alt) body.push(el('p', { class: 'missing' }, `[ ${page.missing_picture_alt} ]`));
  body.push(...page.paragraphs.map((runs, index) => el('p', { class: `prose ${page.style} ${index === 0 && !page.speaker && fillsLines(runs) ? 'opening' : ''}` }, pieces(runs))));
  if (page.fight) body.push(fight(page.fight));
  if (page.notes.length) {
    body.push(
      el('ul', { class: 'notes' }, page.notes.map((note) => el('li', {}, el('i', { html: marks[note.mark] }), el('span', {}, note.text)))),
    );
  }
  if (page.ending) {
    body.push(
      el('p', { class: 'the-end' }, 'The End'),
      choiceList([
        choice('Begin again', () => step('restart')),
        choice('Return to the shelf', closeGame),
      ]),
    );
  } else if (page.extension) {
    body.push(extensionPage(page.extension, { pictures: state.pictures, send: (action) => sendAction('play_extension', { action }) }));
  } else {
    body.push(state.pickingChoiceIndex === null ? storyChoices() : pickChoices());
  }
  body.push(prompt());
  return body;
}

const fillsLines = (runs) => runs.reduce((length, run) => length + run.text.length, 0) > DROP_CAP_MIN_LENGTH;

const prompt = () => el('p', { class: 'prompt', 'aria-hidden': 'true' }, '> ', el('span', { class: 'cursor' }));

function choiceList(items) {
  return el('ol', { class: 'choices' }, items.map((item) => el('li', {}, item)));
}

const choice = (label, onclick, disabled = false) => el('button', { onclick, disabled }, el('span', {}, label));

function storyChoices() {
  return choiceList(
    state.page.choices.map(({ pieces: runs, pick }, index) =>
      choice(
        pieces(runs),
        () => {
          if (!pick) return step('choose', { index });
          state.pickingChoiceIndex = index;
          paint();
        },
        pick?.options.length === 0,
      ),
    ),
  );
}

function pickChoices() {
  const { kind, options } = state.page.choices[state.pickingChoiceIndex].pick;
  const command = kind === 'item' ? 'use_item' : 'cast_spell';
  return choiceList([
    ...options.map(({ id, name }) => choice(name, () => step(command, { id }))),
    choice('Back', () => {
      state.pickingChoiceIndex = null;
      paint();
    }),
  ]);
}

function fight({ player, enemy, round }) {
  const fighter = ({ name, hp, hp_max: most, attack }) =>
    el(
      'div',
      { class: `fighter ${hp * 4 <= most ? 'low' : ''}` },
      el('b', {}, name),
      el('div', { class: 'life' }, el('div', { style: `width:${most > 0 ? Math.max(0, (hp / most) * 100) : 0}%` })),
      el('small', {}, `${hp} / ${most} · ${attack}`),
    );
  return el(
    'div',
    { class: 'fight' },
    el('div', { class: 'fighters' }, fighter(player), el('i', { html: marks.swords }), fighter(enemy)),
    round.map((text) => el('p', { class: 'round' }, text)),
  );
}

function figure(name, alt, place) {
  const image = state.pictures[name];
  if (!image) return el('p', { class: 'missing' }, `[ ${alt || name} ]`);
  const wide = image.width > image.height * 1.15;
  return el(
    'figure',
    { class: `${place} ${wide ? 'wide' : 'tall'} ${image.printed ? 'printed' : 'plate'}` },
    el('img', { src: image.url, alt, width: image.width, height: image.height, decoding: 'sync', draggable: 'false' }),
  );
}

function panel(name) {
  const { page } = state;
  if (name === 'picture') {
    return { kind: 'picture', body: [figure(page.picture.name, page.picture.alt, 'plate-page')] };
  }
  const title = el('h2', {}, titleOf(name));
  const drawn = page.pages[name];
  if (drawn) {
    const send = (action) => sendAction('extension_input', { page: name, action });
    return { kind: name, body: [title, extensionPage(drawn.content, { pictures: state.pictures, send })] };
  }
  const body = {
    sheet: () =>
      page.sheet.map((group) =>
        el('section', { class: 'group' }, el('h3', {}, group.title), group.lines.map((text) => el('p', { class: text === 'None' ? 'none' : '' }, text))),
      ),
    map: mapBody,
    inventory: () =>
      page.items.length
        ? page.items.map((item) =>
            el(
              'section',
              { class: 'item' },
              item.image && state.pictures[item.image] ? figure(item.image, item.name, 'thumb') : null,
              el('div', {}, el('h3', {}, item.name, item.count > 1 ? el('span', {}, ` × ${item.count}`) : null), item.description ? el('p', {}, item.description) : null, item.weight ? el('small', {}, `Weight ${item.weight}`) : null),
            ),
          )
        : [el('p', { class: 'none' }, 'You carry nothing.')],
    log: () =>
      page.log.length ? [el('ul', { class: 'log' }, page.log.map((text) => el('li', {}, text)))] : [el('p', { class: 'none' }, 'No entries yet.')],
  }[name]();
  return { kind: name, body: [title, ...body] };
}

function mapBody() {
  const { map } = state.page;
  if (!map) return [el('p', { class: 'none' }, 'No map yet.')];
  const image = map.image && state.pictures[map.image];
  const drawing = image
    ? el(
        'div',
        { class: `map ${image.printed ? 'printed' : ''}`, style: `--ratio:${image.width / image.height}` },
        el('img', { src: image.url, alt: map.label, width: image.width, height: image.height, decoding: 'sync', draggable: 'false' }),
        map.markers.map(({ kind, x_percent: x, y_percent: y }) =>
          el('span', { class: kind === 'here' ? 'spot here' : 'spot', style: `left:${x}%;top:${y}%` }, kind === 'here' ? '' : String(kind.number)),
        ),
      )
    : null;
  return [
    el('p', { class: 'ribbon' }, map.label),
    drawing,
    el('ul', { class: 'legend' }, map.legend.map(({ mark, text }) => el('li', {}, mark === 'here' ? el('span', { class: 'spot here' }) : el('span', { class: 'spot' }, mark), text))),
  ];
}

function paintShelf() {
  const { shelf, platform } = state;
  const where = {
    desktop: shelf.error ?? `Put .oink files in ${shelf.folder}, or drop one on this window.`,
    ios: 'Put .oink files in the oink folder of the Files app, or add one here.',
    android: 'Add a .oink file here, or open one from another app.',
  }[platform];
  const intro = [
    el('img', { class: 'logo', src: state.logo, alt: '', width: 520, height: 540, decoding: 'sync' }),
    el('h1', {}, 'oink'),
    el('p', { class: 'where' }, where),
    choiceList([
      choice('Add a game', importGame),
      ...(platform === 'desktop' ? [choice('Show the folder', () => ask('show_folder')), choice('Choose another folder', changeFolder)] : []),
    ]),
    prompt(),
  ];
  const games = [
    el('h2', {}, 'Contents'),
    el(
      'ul',
      { class: 'contents' },
      shelf.games.map((game) =>
        el(
          'li',
          {},
          el('button', { disabled: Boolean(game.error), onclick: () => openGame(game.id) }, el('span', {}, game.title), el('small', {}, game.error ?? (game.started ? 'Continue' : 'Begin'))),
        ),
      ),
    ),
  ];
  if (state.spread) {
    paintSide('left', { kind: 'title', head: [], body: intro });
    paintSide('right', { kind: 'contents', head: [menuButton()], body: games });
  } else {
    paintSide('left', { kind: 'title', head: [menuButton()], body: [...intro.slice(0, 2), ...games, ...intro.slice(2)] });
  }
}

async function readShelf() {
  state.shelf = await call('shelf');
}

async function importGame() {
  const id = await ask('import_game');
  if (!id || id === FAILED) return;
  await openGame(id);
}

async function changeFolder() {
  await ask('change_folder');
  await ask(readShelf);
  paint();
}

async function takeOpened() {
  const opened = await ask('take_opened');
  if (opened === FAILED) return;
  if (opened.error) toast(opened.error);
  if (opened.last) await openGame(opened.last);
}

async function openGame(id) {
  menu.close();
  await state.themeLoad;
  if (state.busy) {
    state.waitingGame = id;
    return;
  }
  await step('open_game', { id });
}

async function closeGame() {
  menu.close();
  await alone(async () => {
    await ask(readShelf);
    await move(false, () => {
      state.page = null;
      state.at = { left: 0, right: 0 };
    });
  });
}

const FAILED = Symbol('failed');

async function ask(command, args) {
  try {
    return await (typeof command === 'function' ? command() : call(command, args));
  } catch (error) {
    toast(String(error?.message ?? error));
    return FAILED;
  }
}

const RELOADS_THE_GAME = ['open_game', 'restart'];

function step(command, args) {
  return alone(async () => {
    const page = await ask(command, args);
    if (page !== FAILED) await show(page, command);
  });
}

async function show(page, command) {
  if (page.warning) toast(page.warning);
  const release = RELOADS_THE_GAME.includes(command) ? forgetGame() : () => {};
  const pictures = await loadPictures(page);
  for (const roll of page.rolls) await showRoll(roll);
  await move(true, () => {
    state.page = page;
    state.pictures = pictures;
    state.pickingChoiceIndex = null;
    state.at = { left: 0, right: 0 };
    if (command === 'open_game' || !state.spread || page.picture) state.chosenPanel = null;
  });
  release();
}

function sendAction(command, args) {
  return alone(async () => {
    const page = await ask(command, args);
    if (page === FAILED) return;
    if (command === 'play_extension' && !page.extension) {
      await show(page, command);
      return;
    }
    if (page.warning) toast(page.warning);
    const controls = () => [...document.querySelectorAll('.extension [data-action]')];
    const place = controls().findIndex((node) => node.dataset.action === args.action);
    // The story did not move, so its dice do not roll again.
    state.pictures = await loadPictures(page);
    state.page = { ...page, rolls: [] };
    paint();
    const now = controls();
    const same = now.find((node) => node.dataset.action === args.action) ?? now[Math.min(place, now.length - 1)];
    same?.focus({ preventScroll: true });
  });
}

async function loadPictures(page) {
  const names = [page.picture?.name, page.map?.image, ...page.items.map((item) => item.image), ...[...Object.values(page.pages).map(({ content }) => content), page.extension].filter(Boolean).flatMap(picturesOf)].filter(Boolean);
  const pictures = {};
  for (const name of new Set(names)) pictures[name] = await gamePicture(name, pictureStyle()).catch(() => null);
  return pictures;
}

async function alone(work) {
  if (state.busy) return;
  state.busy = true;
  try {
    await work();
  } finally {
    state.busy = false;
  }
  const id = state.waitingGame;
  state.waitingGame = null;
  if (id) await openGame(id);
}

async function move(forward, update, { fresh = true } = {}) {
  const redraw = () => {
    update();
    paint();
  };
  if (!animated()) return redraw();
  try {
    await motions[theme().motion]({ redraw, forward, fresh });
  } finally {
    book.classList.remove('refresh');
  }
}

const motions = {
  leaf: ({ redraw, forward }) => turn({ stage: $('#turn'), left, right, spread: state.spread, forward, change: redraw }),
  flash: async ({ redraw }) => {
    book.classList.add('refresh');
    await wait(90);
    redraw();
    await wait(70);
  },
  type: ({ redraw, fresh }) => {
    redraw();
    if (fresh) typePages();
  },
};

function typePages() {
  const pages = state.spread ? [left, right] : [left];
  const finishers = pages.map((page) => typeOut(page.querySelector('.flow')));
  state.finishTyping = () => finishers.splice(0).forEach((finish) => finish());
}

function flip(side, by) {
  const to = state.at[side] + by;
  if (to < 0 || to >= state.count[side]) return undefined;
  return alone(() => move(by > 0, () => {
    state.at[side] = to;
  }, { fresh: false }));
}

function showPanel(name) {
  if (state.busy) return;
  state.chosenPanel = name === 'story' || (name === 'picture' && state.page.picture) ? null : name;
  state.at[state.spread ? 'right' : 'left'] = 0;
  paint();
  if (animated() && theme().motion === 'leaf') {
    const flow = (state.spread ? right : left).querySelector('.view');
    flow.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: 'ease-out' });
  }
}

const wait = (time) => new Promise((done) => setTimeout(done, time));

function showRoll(roll) {
  const box = $('#dice');
  const dice = roll.dice.map((die, index) =>
    el(
      'span',
      { class: `die ${die.kept ? '' : 'dropped'}`, style: `--delay:${index * 90}ms` },
      die.photo ? el('img', { src: `dice/${die.photo}.png`, alt: die.label }) : el('b', {}, die.label),
    ),
  );
  return new Promise((done) => {
    const close = () => {
      box.hidden = true;
      box.replaceChildren();
      done();
    };
    const go = el('button', { class: 'go', onclick: close }, 'Continue');
    box.replaceChildren(
      el(
        'div',
        { class: `card ${animated() && theme().tumblingDice ? 'rolling' : ''}`, role: 'dialog', 'aria-label': `${roll.ability} check` },
        el('h2', {}, roll.ability),
        el('div', { class: 'tray' }, dice),
        el('p', { class: 'sum' }, `${roll.dice.filter((die) => die.kept).map((die) => die.label).join(' + ')} · total ${roll.total}`),
        el('p', { class: 'result' }, `${roll.score} against ${roll.target}: `, el('strong', { class: roll.failed ? 'failed' : 'passed' }, roll.outcome)),
        go,
      ),
    );
    box.hidden = false;
    go.focus({ preventScroll: true });
  });
}

async function openMenu() {
  if (state.busy) return;
  const refreshing = menu.open;
  const slots = state.page ? await ask('slots') : [];
  if (state.busy || (refreshing && !menu.open)) return;
  const use = (command, slot) => async () => {
    if (command === 'load') {
      menu.close();
      await step('load', { slot });
    } else if ((await ask('save', { slot })) !== FAILED) {
      openMenu();
    }
  };
  menu.replaceChildren(
    el('button', { class: 'close', 'aria-label': 'Close', onclick: () => menu.close() }, '×'),
    ...(state.page && slots !== FAILED
      ? [
          el('h2', {}, 'Bookmarks'),
          ...slots.map((label, index) =>
            el(
              'div',
              { class: 'slot' },
              el('b', {}, String(index + 1)),
              el('span', { class: label ? '' : 'none' }, label ?? 'Empty'),
              el('button', { onclick: use('save', index + 1) }, 'Save'),
              el('button', { disabled: !label, onclick: use('load', index + 1) }, 'Load'),
            ),
          ),
          el('p', { class: 'hint' }, 'oink also saves by itself after every choice.'),
        ]
      : []),
    el('h2', {}, 'Settings'),
    ...Object.entries(choices).filter(([, { onlyFor, notFor }]) => (!onlyFor || onlyFor === settings.look) && notFor !== settings.look).map(([name, { label, options }]) =>
      el(
        'fieldset',
        {},
        el('legend', {}, label),
        el(
          'div',
          { class: 'options' },
          offered(name, options).map(([value, text]) =>
            el('label', {}, el('input', { type: 'radio', name, value, checked: shownValue(name) === value, onchange: () => choose(name, value) }), el('span', {}, text)),
          ),
        ),
      ),
    ),
    ...(state.page
      ? [
          el(
            'div',
            { class: 'leave' },
            beginAgain(),
            el('button', { onclick: closeGame }, 'Return to the shelf'),
          ),
        ]
      : []),
  );
  if (!menu.open) {
    menu.showModal();
    raiseToast();
  }
}

function beginAgain() {
  const button = el('button', { onclick: () => {
    if (!button.dataset.asked) {
      button.dataset.asked = 'yes';
      button.textContent = 'Click again to start over';
      return;
    }
    menu.close();
    step('restart');
  } }, 'Begin again');
  return button;
}

async function choose(name, value) {
  change(name, value);
  state.themeLoad = loadTheme();
  await state.themeLoad;
  resize();
  if (name === 'look' && menu.open) openMenu();
}

async function loadTheme() {
  const wanted = () => JSON.stringify([settings.look, pictureStyle()]);
  const asked = wanted();
  const { page } = state;
  const style = pictureStyle();
  const logo = style.phosphor ? (await ownPicture(theme().logo, style)).url : theme().logo;
  const pictures = page ? await loadPictures(page) : {};
  if (asked !== wanted()) return;
  state.logo = logo;
  if (page === state.page) state.pictures = pictures;
}

function raiseToast() {
  const box = $('#toast');
  if (box.hidden) return;
  box.hidePopover?.();
  box.showPopover?.();
}

let toasting;
function toast(text) {
  const box = $('#toast');
  box.textContent = text;
  box.hidden = false;
  raiseToast();
  clearTimeout(toasting);
  toasting = setTimeout(() => {
    box.hidePopover?.();
    box.hidden = true;
  }, 6000);
}

function resize() {
  layout();
  if (state.spread) state.at.right = 0;
  if (state.shelf) paint();
}

addEventListener('resize', () => {
  $('#turn').replaceChildren();
  resize();
});

// Focus can scroll a hidden column into view, which would shift the text.
for (const page of [left, right]) {
  const view = page.querySelector('.view');
  view.addEventListener('scroll', () => (view.scrollLeft = 0));
}

book.addEventListener('pointerdown', () => state.finishTyping());

addEventListener('keydown', (event) => {
  state.finishTyping();
  if (menu.open || !$('#dice').hidden || event.metaKey || event.ctrlKey || event.altKey) return;
  if (event.key === 'ArrowRight' || event.key === 'PageDown') flip('left', 1);
  else if (event.key === 'ArrowLeft' || event.key === 'PageUp') flip('left', -1);
  else if (event.key === 'Escape') openMenu();
  else if (/^[1-9]$/.test(event.key) && !event.repeat) left.querySelectorAll('.choices button')[event.key - 1]?.click();
  else return;
  event.preventDefault();
});

let touch = null;
book.addEventListener('pointerdown', (event) => {
  touch = event.pointerType === 'touch' ? { x: event.clientX, y: event.clientY, side: right.contains(event.target) ? 'right' : 'left' } : null;
});
book.addEventListener('pointerup', (event) => {
  if (!touch) return;
  const [dx, dy] = [event.clientX - touch.x, event.clientY - touch.y];
  if (Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.5) flip(touch.side, dx < 0 ? 1 : -1);
  touch = null;
});

async function start() {
  layout();
  book.hidden = false;
  state.platform = await call('platform');
  document.documentElement.style.setProperty('--version', JSON.stringify(`oink ${await call('version')}`));
  await Promise.all(['400 20px Literata', '600 20px Literata', 'italic 20px Literata', '400 20px Garamond', 'italic 400 20px Garamond', '700 20px Garamond', '20px Pirata', '20px Terminus', '20px CGA', '20px Fell', 'italic 20px Fell', '20px Averia', 'italic 20px Averia', '700 20px Averia', '20px Fredericka'].map((font) => document.fonts.load(font)));
  if ((await ask(readShelf)) === FAILED) state.shelf = { folder: '', games: [] };
  await loadTheme();
  paint();
  if (animated() && theme().motion === 'type') typePages();
  await listen('opened', takeOpened);
  await takeOpened();
}

start();
