const PICTURE_TONES = { colour: 'Colour', grey: 'Greys', ink: 'Black ink' };

export const choices = {
  look: { label: 'Theme', options: { eink: 'E-ink', pencil: 'Pencil', book: 'Old book', terminal: 'Terminal', cosmic: 'Cosmic' } },
  phosphor: { label: 'Screen', options: { amber: 'Amber', green: 'Green' }, onlyFor: 'terminal' },
  pages: { label: 'Pages', options: { auto: 'Automatic', two: 'Two', one: 'One' } },
  pictures: { label: 'Pictures', options: PICTURE_TONES, notFor: 'pencil' },
  pencilPictures: { label: 'Pictures', options: PICTURE_TONES, onlyFor: 'pencil' },
  motion: { label: 'Animation', options: { on: 'On', off: 'Off' } },
  size: { label: 'Text size', options: { 1: 'S', 2: 'M', 3: 'L', 4: 'XL' } },
};

const KEY = 'oink-settings';

export const settings = { look: 'eink', phosphor: 'amber', pages: 'auto', pictures: 'colour', pencilPictures: 'grey', motion: 'on', size: '2', ...stored() };

function stored() {
  try {
    const saved = Object.entries(JSON.parse(localStorage.getItem(KEY)) ?? {});
    return Object.fromEntries(saved.filter(([name, value]) => value in (choices[name]?.options ?? {})));
  } catch {
    return {};
  }
}

export function change(name, value) {
  settings[name] = value;
  localStorage.setItem(KEY, JSON.stringify(settings));
}

export const animated = () =>
  settings.motion === 'on' && !matchMedia('(prefers-reduced-motion: reduce)').matches;
