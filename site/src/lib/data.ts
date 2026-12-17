import type { KeyRow } from '../components/KeyFilter';

const C = 'Ctrl';
const S = 'Shift';

export const KEYS: (KeyRow & { id: string })[] = [
  { id: 'palette', action: 'Command palette', combos: [[C, S, 'Space']] },
  { id: 'ask', action: 'Ask Claude', combos: [[C, S, 'Y']] },
  { id: 'git', action: 'Git changes', combos: [[C, S, 'J']] },
  { id: 'splitV', action: 'Split vertical', combos: [[C, S, 'E']] },
  { id: 'splitH', action: 'Split horizontal', combos: [[C, S, 'O']] },
  { id: 'close', action: 'Close pane', combos: [[C, S, 'W']] },
  { id: 'focus', action: 'Move focus', combos: [['Alt', 'Arrows']] },
  { id: 'resize', action: 'Resize pane (or drag a divider)', combos: [[C, S, 'Arrows']] },
  { id: 'swap', action: 'Swap pane with neighbour (or drag a title)', combos: [['Alt', S, 'Arrows']] },
  { id: 'zoom', action: 'Zoom pane', combos: [[C, S, 'X']] },
  { id: 'font', action: 'Font zoom in, out, reset', combos: [[C, '='], [C, '-'], [C, '0']] },
  { id: 'newTab', action: 'New tab', combos: [[C, S, 'T']] },
  { id: 'tabNav', action: 'Next or previous tab', combos: [[C, 'PageDown'], [C, 'PageUp']] },
  { id: 'tabN', action: 'Go to tab N', combos: [['Alt', '1'], ['Alt', '9']] },
  { id: 'tabMove', action: 'Move tab', combos: [[C, S, 'PageUp'], [C, S, 'PageDown']] },
  { id: 'tabRename', action: 'Rename tab', combos: [[C, S, 'R']] },
  { id: 'bcast', action: 'Broadcast to group', combos: [[C, S, 'G']] },
  { id: 'member', action: 'Toggle group member', combos: [[C, S, 'B']] },
  { id: 'copy', action: 'Copy', combos: [[C, S, 'C']] },
  { id: 'paste', action: 'Paste', combos: [[C, S, 'V']] },
  { id: 'selAll', action: 'Select all', combos: [[C, S, 'A']] },
  { id: 'clear', action: 'Clear scrollback', combos: [[C, S, 'K']] },
  { id: 'search', action: 'Search scrollback', combos: [[C, S, 'F']] },
  { id: 'prefs', action: 'Preferences', combos: [[C, S, 'P']] },
];
