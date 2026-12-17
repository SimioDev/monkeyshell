export type Rect = { x: number; y: number; w: number; h: number };
export type Dir = 'row' | 'col';
export type Leaf = { t: 'leaf'; id: string };
export type Split = { t: 'split'; dir: Dir; r: number; a: Node; b: Node };
export type Node = Leaf | Split;
export type Divider = { path: string; dir: Dir; rect: Rect; pos: number };

export const FULL: Rect = { x: 0, y: 0, w: 1, h: 1 };

export const leaf = (id: string): Leaf => ({ t: 'leaf', id });
export const split = (dir: Dir, r: number, a: Node, b: Node): Split => ({ t: 'split', dir, r, a, b });

export function computeLayout(node: Node, rect: Rect = FULL, path = '', out = { panes: {} as Record<string, Rect>, divs: [] as Divider[] }) {
  if (node.t === 'leaf') {
    out.panes[node.id] = rect;
    return out;
  }
  const row = node.dir === 'row';
  const ra: Rect = row ? { ...rect, w: rect.w * node.r } : { ...rect, h: rect.h * node.r };
  const rb: Rect = row
    ? { x: rect.x + ra.w, y: rect.y, w: rect.w - ra.w, h: rect.h }
    : { x: rect.x, y: rect.y + ra.h, w: rect.w, h: rect.h - ra.h };
  out.divs.push({ path, dir: node.dir, rect, pos: row ? rb.x : rb.y });
  computeLayout(node.a, ra, path + 'a', out);
  computeLayout(node.b, rb, path + 'b', out);
  return out;
}

export function setRatio(node: Node, path: string, r: number): Node {
  if (node.t === 'leaf') return node;
  if (path === '') return { ...node, r };
  const [h, ...rest] = path;
  const p = rest.join('');
  return h === 'a' ? { ...node, a: setRatio(node.a, p, r) } : { ...node, b: setRatio(node.b, p, r) };
}

export function getAt(node: Node, path: string): Node {
  let n = node;
  for (const c of path) {
    if (n.t === 'leaf') break;
    n = c === 'a' ? n.a : n.b;
  }
  return n;
}

export function replaceLeaf(node: Node, id: string, repl: Node): Node {
  if (node.t === 'leaf') return node.id === id ? repl : node;
  return { ...node, a: replaceLeaf(node.a, id, repl), b: replaceLeaf(node.b, id, repl) };
}

export function removeLeaf(node: Node, id: string): Node | null {
  if (node.t === 'leaf') return node.id === id ? null : node;
  const a = removeLeaf(node.a, id);
  const b = removeLeaf(node.b, id);
  if (!a) return b;
  if (!b) return a;
  return { ...node, a, b };
}

export function swapLeaves(node: Node, x: string, y: string): Node {
  if (node.t === 'leaf') return node.id === x ? leaf(y) : node.id === y ? leaf(x) : node;
  return { ...node, a: swapLeaves(node.a, x, y), b: swapLeaves(node.b, x, y) };
}

export function pathTo(node: Node, id: string, path = ''): string | null {
  if (node.t === 'leaf') return node.id === id ? path : null;
  return pathTo(node.a, id, path + 'a') ?? pathTo(node.b, id, path + 'b');
}

export function leafIds(node: Node): string[] {
  return node.t === 'leaf' ? [node.id] : [...leafIds(node.a), ...leafIds(node.b)];
}

export function neighbour(rects: Record<string, Rect>, from: string, dx: number, dy: number): string | null {
  const f = rects[from];
  if (!f) return null;
  const cx = f.x + f.w / 2;
  const cy = f.y + f.h / 2;
  let best: string | null = null;
  let score = Infinity;
  for (const [id, r] of Object.entries(rects)) {
    if (id === from) continue;
    const ox = r.x + r.w / 2 - cx;
    const oy = r.y + r.h / 2 - cy;
    const along = ox * dx + oy * dy;
    if (along <= 0.01) continue;
    const across = Math.abs(ox * dy) + Math.abs(oy * dx);
    const s = along + across * 2;
    if (s < score) {
      score = s;
      best = id;
    }
  }
  return best;
}

export function fuzzy(query: string, text: string): number {
  const q = query.trim().toLowerCase();
  if (!q) return 1;
  const t = text.toLowerCase();
  let ti = 0;
  let score = 0;
  let prev = -2;
  for (const ch of q) {
    const at = t.indexOf(ch, ti);
    if (at < 0) return 0;
    score += at === prev + 1 ? 3 : at === 0 || t[at - 1] === ' ' ? 2 : 1;
    prev = at;
    ti = at + 1;
  }
  return score + (t.includes(q) ? 10 : 0);
}
