import mask from './monkey-cells.txt?raw';

const rows = mask.trim().split('\n');
const MR = rows.length;
const MC = rows[0].length;
const GLYPHS = ['0', '1', '+', ':', '/', '#', '%', '>'];

function hash(x: number, y: number) {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = (h ^ (h >>> 13)) * 1274126177;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
}

const LEVELS = 8;
const ATLAS_CHARS = [...GLYPHS, '·', '.'];

export function startCells(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  let W = 0;
  let H = 0;
  let cell = 12;
  let ox = 0;
  let oy = 0;
  let px = -999;
  let py = -999;
  let tx = -999;
  let ty = -999;
  let visible = true;
  let raf = 0;
  let t0 = -1;
  let last = 0;
  let sx = 0;
  let amp = 1;
  let atlas: HTMLCanvasElement | null = null;
  let tile = 0;
  let dprNow = 1;

  const buildAtlas = () => {
    const a = document.createElement('canvas');
    tile = Math.ceil(cell * dprNow * 1.2);
    a.width = tile * ATLAS_CHARS.length;
    a.height = tile * LEVELS * 2;
    const c = a.getContext('2d')!;
    c.font = `500 ${cell * 0.95 * dprNow}px "JetBrains Mono", monospace`;
    c.textBaseline = 'top';
    for (let ci = 0; ci < ATLAS_CHARS.length; ci++) {
      for (let li = 0; li < LEVELS; li++) {
        const al = (li + 1) / LEVELS;
        c.fillStyle = `rgba(60,244,126,${al})`;
        c.fillText(ATLAS_CHARS[ci], ci * tile, li * tile);
        c.fillStyle = `rgba(190,255,215,${al})`;
        c.fillText(ATLAS_CHARS[ci], ci * tile, (LEVELS + li) * tile);
      }
    }
    atlas = a;
  };

  const resize = () => {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const r = canvas.getBoundingClientRect();
    W = r.width;
    H = r.height;
    canvas.width = Math.round(W * dpr);
    canvas.height = Math.round(H * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    dprNow = dpr;
    amp = W < 700 ? 0.4 : W < 1150 ? 0.3 : 1;
    cell = W < 700 ? 9 : W < 1100 ? 11 : W < 1700 ? 14 : W < 2200 ? 18 : 24;
    const wide = W >= 1150;
    const cx = wide ? W * 0.7 : W * 0.5;
    atlas = null;
    ox = Math.round(cx - (MC * cell) / 2);
    oy = Math.round(wide ? 40 : 40);
    if (reduce) draw(0);
  };

  const draw = (t: number) => {
    if (!atlas) buildAtlas();
    ctx.clearRect(0, 0, W, H);
    if (t0 < 0) t0 = t;
    const sweep = Math.min((t - t0) * 0.00024, 1.5);
    const scanY = oy + sweep * MR * cell - MR * cell * 0.2;
    ctx.fillStyle = 'rgba(60,244,126,0.10)';
    const step = cell * 4;
    for (let y = step / 2; y < H; y += step) for (let x = step / 2; x < W; x += step) ctx.fillRect(Math.round(x), Math.round(y), 1.5, 1.5);
    const tw = tile / dprNow;
    for (let my = 0; my < MR; my++) {
      const row = rows[my];
      for (let mx = 0; mx < MC; mx++) {
        const k = row[mx];
        if (k === '.') continue;
        const x = ox + mx * cell;
        const y = oy + my * cell;
        const dx = x + cell / 2 - px;
        const dy = y + cell / 2 - py;
        const near = Math.max(0, 1 - Math.hypot(dx, dy) / 170);
        const scan = Math.max(0, 1 - Math.abs(y - scanY) / 46);
        const h = hash(mx, my);
        let ci: number;
        let a: number;
        let row2 = 0;
        if (k === 'g' || k === 'w') {
          const flick = reduce ? 0 : Math.floor(t / 900 + h * 9) % 8;
          ci = near > 0.45 ? 5 : (Math.floor(h * 8) + flick) % 8;
          a = (0.38 + h * 0.3 + near * 0.6 + scan * 0.5) * amp;
        } else {
          ci = h > 0.5 ? 8 : 9;
          a = (0.12 + near * 0.3 + scan * 0.14) * amp;
          row2 = LEVELS;
        }
        const li = Math.max(0, Math.min(LEVELS - 1, Math.round(Math.min(a, 1) * LEVELS) - 1));
        ctx.drawImage(atlas!, ci * tile, (row2 + li) * tile, tile, tile, x, y, tw, tw);
      }
    }
  };

  let until = 0;
  const wake = (ms: number) => {
    until = Math.max(until, performance.now() + ms);
    if (!raf) raf = requestAnimationFrame(loop);
  };

  function loop(t: number) {
    raf = 0;
    if (!visible || document.hidden) return;
    if (t < until) raf = requestAnimationFrame(loop);
    if (t - last < 80) return;
    last = t;
    px += (tx - px) * 0.25;
    py += (ty - py) * 0.25;
    draw(t);
  }

  const onMove = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    tx = e.clientX - r.left;
    ty = e.clientY - r.top;
    if (px < -900) {
      px = tx;
      py = ty;
    }
    if (ty > -200 && ty < H + 200) wake(900);
  };

  const onScroll = () => {
    const y = window.scrollY;
    if (Math.abs(y - sx) > 0) canvas.style.transform = `translate3d(0, ${Math.min(y, 900) * 0.12}px, 0)`;
    sx = y;
  };

  resize();
  window.addEventListener('resize', resize);
  document.fonts?.load('500 12px "JetBrains Mono"').then(() => reduce && draw(0));
  if (!reduce) {
    window.addEventListener('pointermove', onMove, { passive: true });
    window.addEventListener('scroll', onScroll, { passive: true });
    new IntersectionObserver((en) => {
      visible = en[0].isIntersecting;
      if (visible) wake(300);
    }).observe(canvas);
    wake(0);
  }
}

export function startReveal() {
  const els = Array.from(document.querySelectorAll<HTMLElement>('.reveal'));
  if (!('IntersectionObserver' in window) || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (e.isIntersecting) {
          (e.target as HTMLElement).dataset.r = '1';
          io.unobserve(e.target);
        }
      }
    },
    { rootMargin: '0px 0px -8% 0px' },
  );
  els.forEach((el, i) => {
    const r = el.getBoundingClientRect();
    if (r.top > window.innerHeight * 0.92) {
      el.dataset.r = '0';
      el.style.setProperty('--d', String(i % 3));
      io.observe(el);
    }
  });
}
