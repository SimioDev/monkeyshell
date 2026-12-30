import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent as RKey, PointerEvent as RPtr } from 'react';
import { AnimatePresence, LazyMotion, domAnimation, m, useReducedMotion } from 'motion/react';
import {
  FULL, computeLayout, fuzzy, getAt, leaf, leafIds, neighbour, pathTo, removeLeaf, replaceLeaf, setRatio, split, swapLeaves,
  type Node, type Rect,
} from '../lib/layout';

type Seg = [string, string];
type Line = Seg[];
type Status = 'run' | 'wait' | 'idle';
type PaneData = { title: string; status: Status; lines: Line[]; input: string };
type State = {
  tree: Node;
  panes: Record<string, PaneData>;
  focus: string;
  zoom: string | null;
  bcast: boolean;
  next: number;
  spawn: Record<string, Rect>;
};
type Ui = Record<string, string>;
type Props = { preset: 'hero' | 'bench'; tools: string; height?: string; ui: Ui };

const PR: Seg = ['pr', '❯'];

function presetState(kind: 'hero' | 'bench'): State {
  const cmd = (path: string, c: string): Line => [['p', path], PR, ['w', ' ' + c]];
  const comp = (n: string): Line => [['g', '   Compiling'], ['d', ' ' + n]];
  const build: Line[] = [
    cmd('~/monkeyshell', 'git pull --ff-only'),
    [['d', 'Already up to date.']],
    cmd('~/monkeyshell', 'cargo build --release -p monkeyshell'),
    comp('wgpu v30.0.2'),
    comp('glyphon v0.12.0'),
    comp('winit v0.30.13'),
    comp('egui v0.37.0'),
    comp('alacritty_terminal v0.25.1'),
    comp('monkeyshell_vt v0.10.0'),
    comp('monkeyshell_pty v0.10.0'),
    comp('monkeyshell_config v0.10.0'),
    comp('monkeyshell_panel v0.10.0'),
    comp('monkeyshell_plugin v0.10.0'),
    comp('monkeyshell_renderer v0.10.0'),
    comp('monkeyshell v0.10.0'),
    [['g', '    Finished'], ['d', ' release profile [optimized] target(s)']],
    cmd('~/monkeyshell', 'cargo clippy --workspace --all-targets -- -D warnings'),
    [['g', '    Checking'], ['d', ' monkeyshell v0.10.0']],
    [['g', '    Finished'], ['d', ' dev profile']],
    cmd('~/monkeyshell', 'cargo test -p monkeyshell_config'),
    [['d', '   Compiling monkeyshell_config v0.10.0']],
    [['g', 'test result: ok.'], ['d', ' all tests passed']],
  ];
  const agent: Line[] = [
    [['d', '> the key match misses the new palette action']],
    [['y', '● '], ['w', 'Search '], ['p', 'KeyAction']],
    [['d', '  found 6 matches in 3 files']],
    [['y', '● '], ['w', 'Read '], ['p', 'event_handler.rs']],
    [['y', '● '], ['w', 'Read '], ['p', 'monkeyshell_config/src/lib.rs']],
    [['d', '  the match at line 601 has no OpenPalette arm']],
    [['y', '● '], ['w', 'Edit '], ['p', 'event_handler.rs']],
    [['g', '  + KeyAction::OpenPalette => self.open_palette(),']],
    [['y', '? '], ['w', 'Apply this change? '], ['d', '(y/n)']],
  ];
  const git: Line[] = [
    cmd('~/monkeyshell', 'git status -sb'),
    [['g', '## main...origin/main']],
    [['y', ' M '], ['w', 'CHANGELOG.md']],
    [['y', ' M '], ['w', 'README.md']],
    [['y', ' M '], ['w', 'monkeyshell/src/event_handler.rs']],
    cmd('~/monkeyshell', 'git diff --stat'),
    [['d', ' CHANGELOG.md                       |  2 ++']],
    [['d', ' README.md                          |  4 ++--']],
    [['d', ' monkeyshell/src/event_handler.rs   |  8 ++++++--']],
    [['d', ' 3 files changed, 11 insertions(+), 3 deletions(-)']],
    cmd('~/monkeyshell', 'git log --oneline -3'),
    [['y', 'e2b8f24'], ['w', ' Freeze the Claude timer when a run ends']],
    [['y', '1025acc'], ['w', ' Fix stale terminal grids after panes close']],
    [['y', '0faec87'], ['w', ' Make pane resizing and saved layouts robust']],
  ];
  const panes: Record<string, PaneData> = {
    p1: { title: 'cargo test', status: 'run', lines: build, input: '' },
    p2: { title: 'claude', status: 'wait', lines: agent, input: '' },
    p3: { title: '~/monkeyshell', status: 'idle', lines: git, input: '' },
  };
  const tree =
    kind === 'hero'
      ? split('col', 0.5, leaf('p1'), split('row', 0.5, leaf('p2'), leaf('p3')))
      : split('row', 0.52, leaf('p1'), split('col', 0.5, leaf('p2'), leaf('p3')));
  return { tree, panes, focus: 'p1', zoom: null, bcast: false, next: 4, spawn: {} };
}

const GIT_FILES: { name: string; stat: string; diff: [string, string][] }[] = [
  {
    name: 'CHANGELOG.md',
    stat: '+2',
    diff: [
      ['hk', '@@ ## Unreleased @@'],
      ['', ' - Pane titles are centered in their bar.'],
      ['a', '+- Git changes view, opened from the command palette.'],
      ['a', '+- Ask AI shows model, tokens, cost and context.'],
    ],
  },
  {
    name: 'README.md',
    stat: '+1 -1',
    diff: [
      ['hk', '@@ ## Plugins @@'],
      ['rm', '-Plugins add actions to the right-click menu.'],
      ['a', '+Plugins add actions to the menu and the palette.'],
      ['', ' Importing never runs anything until you trust it.'],
    ],
  },
  {
    name: 'site/index.html',
    stat: '+1',
    diff: [
      ['hk', '@@ <head> @@'],
      ['', ' <meta charset="utf-8">'],
      ['a', '+<title>MonkeyShell</title>'],
    ],
  },
];

type Action = { id: string; label: string; keys: string; plugin?: boolean };
const ACTIONS: Action[] = [
  { id: 'splitRow', label: 'Split vertical', keys: 'Ctrl+Shift+E' },
  { id: 'splitCol', label: 'Split horizontal', keys: 'Ctrl+Shift+O' },
  { id: 'close', label: 'Close pane', keys: 'Ctrl+Shift+W' },
  { id: 'zoom', label: 'Zoom pane', keys: 'Ctrl+Shift+X' },
  { id: 'bcast', label: 'Toggle broadcast', keys: 'Ctrl+Shift+G' },
  { id: 'git', label: 'Git changes', keys: 'Ctrl+Shift+J' },
  { id: 'ask', label: 'Ask AI', keys: 'Ctrl+Shift+Y' },
  { id: 'plugin', label: 'Copy as Markdown', keys: 'Ctrl+Shift+M', plugin: true },
  { id: 'search', label: 'Search scrollback', keys: 'Ctrl+Shift+F' },
  { id: 'tab', label: 'New tab', keys: 'Ctrl+Shift+T' },
  { id: 'prefs', label: 'Preferences', keys: 'Ctrl+Shift+P' },
];

const SPRING = { type: 'spring' as const, stiffness: 340, damping: 34, mass: 0.9 };
const pct = (r: Rect) => ({ left: `${r.x * 100}%`, top: `${r.y * 100}%`, width: `${r.w * 100}%`, height: `${r.h * 100}%` });

export default function TerminalDemo({ preset, tools, height, ui }: Props) {
  const [s, setS] = useState<State>(() => presetState(preset));
  const [pal, setPal] = useState<{ q: string; sel: number } | null>(null);
  const [git, setGit] = useState<number | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [drag, setDrag] = useState<{ id: string; x: number; y: number; over: string | null } | null>(null);
  const activeRef = useRef<string | null>(null);
  const stage = useRef<HTMLDivElement>(null);
  const win = useRef<HTMLDivElement>(null);
  const palIn = useRef<HTMLInputElement>(null);
  const toastT = useRef<number>(0);
  const reduce = useReducedMotion();

  const layout = useMemo(() => computeLayout(s.tree), [s.tree]);
  const ids = useMemo(() => leafIds(s.tree), [s.tree]);

  const say = useCallback((msg: string) => {
    setToast(msg);
    window.clearTimeout(toastT.current);
    toastT.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const focusWin = () => win.current?.focus({ preventScroll: true });

  const act = useCallback(
    (id: string) => {
      switch (id) {
        case 'splitRow':
        case 'splitCol':
          setS((p) => {
            if (leafIds(p.tree).length >= 6) {
              say(ui.toastLimit);
              return p;
            }
            const nid = `p${p.next}`;
            const dir = id === 'splitRow' ? 'row' : 'col';
            const from = computeLayout(p.tree).panes[p.focus] ?? FULL;
            return {
              ...p,
              tree: replaceLeaf(p.tree, p.focus, split(dir, 0.5, leaf(p.focus), leaf(nid))),
              panes: { ...p.panes, [nid]: { title: 'zsh', status: 'idle', lines: [], input: '' } },
              focus: nid,
              zoom: null,
              next: p.next + 1,
              spawn: { ...p.spawn, [nid]: from },
            };
          });
          break;
        case 'close':
          setS((p) => {
            const rest = removeLeaf(p.tree, p.focus);
            if (!rest || leafIds(p.tree).length < 2) {
              say(ui.toastLast);
              return p;
            }
            const order = leafIds(p.tree);
            const i = order.indexOf(p.focus);
            const remaining = leafIds(rest);
            const panes = { ...p.panes };
            delete panes[p.focus];
            return { ...p, tree: rest, panes, focus: remaining[Math.min(i, remaining.length - 1)], zoom: null };
          });
          break;
        case 'zoom':
          setS((p) => ({ ...p, zoom: p.zoom ? null : p.focus }));
          break;
        case 'bcast':
          setS((p) => {
            say(p.bcast ? ui.toastBcastOff : ui.toastBcastOn);
            return { ...p, bcast: !p.bcast };
          });
          break;
        case 'git':
          setPal(null);
          setGit(0);
          break;
        case 'ask':
          document.getElementById('claude')?.scrollIntoView({ behavior: reduce ? 'auto' : 'smooth' });
          window.dispatchEvent(new CustomEvent('ms:ask'));
          break;
        case 'plugin':
          say(ui.toastPlugin);
          break;
        case 'palette':
          setGit(null);
          setPal({ q: '', sel: 0 });
          break;
        case 'reset':
          setS(presetState(preset));
          setGit(null);
          setPal(null);
          break;
        default:
          say(ui.toastNope);
      }
    },
    [preset, reduce, say, ui],
  );

  useEffect(() => {
    if (preset === 'bench' && window.matchMedia('(max-width: 40rem)').matches) setS(presetState('hero'));
  }, [preset]);

  useEffect(() => {
    if (pal) palIn.current?.focus();
  }, [pal !== null]);

  const results = useMemo(() => {
    if (!pal) return [];
    return ACTIONS.map((a) => ({ a, sc: fuzzy(pal.q, a.label) }))
      .filter((x) => x.sc > 0)
      .sort((x, y) => y.sc - x.sc)
      .map((x) => x.a);
  }, [pal?.q]);

  const closeOverlay = () => {
    setPal(null);
    setGit(null);
    focusWin();
  };

  const runPal = (a: Action | undefined) => {
    if (!a) return;
    setPal(null);
    act(a.id);
    if (a.id !== 'git' && a.id !== 'ask') focusWin();
  };

  const onPalKey = (e: RKey<HTMLInputElement>) => {
    e.stopPropagation();
    if (e.key === 'Escape') {
      e.preventDefault();
      closeOverlay();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      setPal((p) => p && { ...p, sel: Math.min(p.sel + 1, Math.max(results.length - 1, 0)) });
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setPal((p) => p && { ...p, sel: Math.max(p.sel - 1, 0) });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      runPal(results[pal?.sel ?? 0]);
    }
  };

  const nudge = (dx: number, dy: number) => {
    setS((p) => {
      const path = pathTo(p.tree, p.focus);
      if (path === null) return p;
      const axis = dx !== 0 ? 'row' : 'col';
      for (let i = path.length - 1; i >= 0; i--) {
        const sp = path.slice(0, i);
        const node = getAt(p.tree, sp);
        if (node.t === 'split' && node.dir === axis) {
          const r = Math.min(0.85, Math.max(0.15, node.r + (dx + dy) * 0.05));
          return { ...p, tree: setRatio(p.tree, sp, r) };
        }
      }
      return p;
    });
  };

  const onKey = (e: RKey<HTMLDivElement>) => {
    if (e.target instanceof HTMLInputElement) return;
    const k = e.key;
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    if (k === 'Escape') {
      if (pal || git !== null) {
        e.preventDefault();
        closeOverlay();
      }
      return;
    }
    if (git !== null || pal) return;
    if (e.ctrlKey && e.shiftKey && !e.altKey) {
      const map: Record<string, string> = { e: 'splitRow', o: 'splitCol', x: 'zoom', g: 'bcast', j: 'git', y: 'ask', ' ': 'palette' };
      const id = map[k.toLowerCase()];
      if (id) {
        e.preventDefault();
        act(id);
        return;
      }
      if (arrows[k]) {
        e.preventDefault();
        nudge(...arrows[k]);
        return;
      }
    }
    if (e.altKey && arrows[k]) {
      e.preventDefault();
      const [dx, dy] = arrows[k];
      const to = neighbour(layout.panes, s.focus, dx, dy);
      if (!to) return;
      if (e.shiftKey) setS((p) => ({ ...p, tree: swapLeaves(p.tree, p.focus, to) }));
      else setS((p) => ({ ...p, focus: to }));
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (k === 'Enter') {
      e.preventDefault();
      setS((p) => {
        const targets = p.bcast ? Object.keys(p.panes) : [p.focus];
        const panes = { ...p.panes };
        for (const t of targets) {
          const pd = panes[t];
          const line: Line = [PR, ['w', ' ' + pd.input]];
          panes[t] = pd.input.trim() === 'clear' ? { ...pd, lines: [], input: '' } : { ...pd, lines: [...pd.lines.slice(-40), line], input: '' };
        }
        return { ...p, panes };
      });
    } else if (k === 'Backspace') {
      e.preventDefault();
      setS((p) => {
        const targets = p.bcast ? Object.keys(p.panes) : [p.focus];
        const panes = { ...p.panes };
        for (const t of targets) panes[t] = { ...panes[t], input: panes[t].input.slice(0, -1) };
        return { ...p, panes };
      });
    } else if (k.length === 1) {
      e.preventDefault();
      setS((p) => {
        const targets = p.bcast ? Object.keys(p.panes) : [p.focus];
        const panes = { ...p.panes };
        for (const t of targets) if (panes[t].input.length < 60) panes[t] = { ...panes[t], input: panes[t].input + k };
        return { ...p, panes };
      });
    }
  };

  const rel = (e: { clientX: number; clientY: number }) => {
    const b = stage.current!.getBoundingClientRect();
    return { fx: (e.clientX - b.left) / b.width, fy: (e.clientY - b.top) / b.height, px: e.clientX - b.left, py: e.clientY - b.top };
  };

  const startDividerDrag = (e: RPtr<HTMLDivElement>, path: string, dir: 'row' | 'col', rect: Rect) => {
    e.preventDefault();
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    activeRef.current = path;
    el.dataset.a = 'true';
    const move = (ev: PointerEvent) => {
      const { fx, fy } = rel(ev);
      const r = dir === 'row' ? (fx - rect.x) / rect.w : (fy - rect.y) / rect.h;
      const c = Math.min(0.85, Math.max(0.15, r));
      setS((p) => ({ ...p, tree: setRatio(p.tree, path, c) }));
    };
    const up = () => {
      activeRef.current = null;
      el.dataset.a = 'false';
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const startTitleDrag = (e: RPtr<HTMLDivElement>, id: string) => {
    if ((e.target as HTMLElement).closest('button,input')) return;
    setS((p) => ({ ...p, focus: id }));
    focusWin();
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const sx = e.clientX;
    const sy = e.clientY;
    let started = false;
    const overAt = (ev: PointerEvent) => {
      const { fx, fy } = rel(ev);
      return Object.entries(layout.panes).find(([pid, r]) => pid !== id && fx >= r.x && fx <= r.x + r.w && fy >= r.y && fy <= r.y + r.h)?.[0] ?? null;
    };
    const move = (ev: PointerEvent) => {
      if (!started && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 6) return;
      started = true;
      const { px, py } = rel(ev);
      setDrag({ id, x: px, y: py, over: overAt(ev) });
    };
    const up = (ev: PointerEvent) => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      if (started) {
        const over = overAt(ev);
        if (over) setS((p) => ({ ...p, tree: swapLeaves(p.tree, id, over), focus: id }));
      }
      setDrag(null);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const commitName = (id: string, v: string) => {
    const t = v.trim();
    if (t) setS((p) => ({ ...p, panes: { ...p.panes, [id]: { ...p.panes[id], title: t.slice(0, 28) } } }));
    setEditing(null);
    focusWin();
  };

  const zoomed = s.zoom && layout.panes[s.zoom] ? s.zoom : null;
  const instant = activeRef.current !== null || reduce;

  const toolBtns = tools === 'all' ? ['splitV', 'splitH', 'zoom', 'bcast', 'close', 'palette', 'git', 'reset'] : ['palette', 'git'];
  const toolMeta: Record<string, [string, string]> = {
    splitV: [ui.splitV, 'Ctrl+Shift+E'],
    splitH: [ui.splitH, 'Ctrl+Shift+O'],
    zoom: [ui.zoom, 'Ctrl+Shift+X'],
    bcast: [ui.bcast, 'Ctrl+Shift+G'],
    close: [ui.close, ''],
    palette: [ui.palette, 'Ctrl+Shift+Space'],
    git: [ui.git, 'Ctrl+Shift+J'],
    reset: [ui.reset, ''],
  };
  const toolAct: Record<string, string> = { splitV: 'splitRow', splitH: 'splitCol' };


  return (
    <LazyMotion features={domAnimation} strict>
      <div className="demo" style={{ ['--demo-h' as string]: height }}>
        <div
          className="win"
          ref={win}
          tabIndex={0}
          role="group"
          aria-label={ui.label}
          onKeyDown={onKey}
        >
          <div className="win-bar" aria-hidden="true">
            <span className="win-tab">monkeyshell</span>
            <span className="win-tab off">api</span>
            <span className="win-tab off">+</span>
            <em className="illus">{ui.illus}</em>
          </div>
          <div className="stage" ref={stage}>
            <AnimatePresence initial={false}>
              {ids.map((id) => {
                const pd = s.panes[id];
                if (!pd) return null;
                const isZ = zoomed === id;
                const hidden = zoomed !== null && !isZ;
                const rect = isZ ? FULL : layout.panes[id];
                const from = s.spawn[id];
                const focused = s.focus === id;
                const lines = pd.lines.slice(-24);
                return (
                  <m.div
                    key={id}
                    className="pane"
                    data-f={focused}
                    data-drag={drag?.id === id}
                    data-drop={drag?.over === id}
                    style={{ zIndex: isZ ? 4 : 1, pointerEvents: hidden ? 'none' : 'auto' }}
                    initial={from ? { ...pct(from), opacity: 0, scale: 0.96 } : pct(rect)}
                    animate={{ ...pct(rect), opacity: hidden ? 0 : 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.94 }}
                    transition={instant ? { duration: 0 } : SPRING}
                    onPointerDown={() => {
                      if (!focused) setS((p) => ({ ...p, focus: id }));
                    }}
                  >
                    <div className="pane-in">
                      <div className="pane-bar" onPointerDown={(e) => startTitleDrag(e, id)} onDoubleClick={() => setEditing(id)}>
                        <span className="dot" data-s={pd.status} aria-label={pd.status === 'run' ? ui.statusRun : pd.status === 'wait' ? ui.statusWait : ui.statusIdle} role="img" />
                        <span className="pane-title">
                          {s.bcast && <span className="bc" aria-hidden="true">◉</span>}
                          {editing === id ? (
                            <input
                              autoFocus
                              defaultValue={pd.title}
                              aria-label={ui.paneTitle}
                              onBlur={(e) => commitName(id, e.currentTarget.value)}
                              onKeyDown={(e) => {
                                e.stopPropagation();
                                if (e.key === 'Enter') commitName(id, e.currentTarget.value);
                                if (e.key === 'Escape') {
                                  setEditing(null);
                                  focusWin();
                                }
                              }}
                            />
                          ) : (
                            pd.title
                          )}
                        </span>
                        <button
                          className="pane-x"
                          type="button"
                          aria-label={ui.closePane.replace('{t}', pd.title)}
                          onClick={() => {
                            setS((p) => ({ ...p, focus: id }));
                            window.setTimeout(() => act('close'), 0);
                          }}
                        >
                          ×
                        </button>
                      </div>
                      <div className="pane-body" aria-hidden="true">
                        {lines.map((ln, i) => (
                          <div className="ln" key={i}>
                            {ln.map(([c, t], j) => (
                              <span className={c} key={j}>
                                {t}
                              </span>
                            ))}
                          </div>
                        ))}
                        <div className="ln">
                          <span className="pr">❯</span> {pd.input}
                          {focused && <span className="cur" />}
                        </div>
                      </div>
                    </div>
                    {isZ && <span className="zoomtag">ZOOM</span>}
                  </m.div>
                );
              })}
            </AnimatePresence>
            {!zoomed &&
              layout.divs.map((d) => {
                const row = d.dir === 'row';
                const st = row
                  ? { left: `${d.pos * 100}%`, top: `calc(${d.rect.y * 100}% + 10px)`, height: `calc(${d.rect.h * 100}% - 20px)` }
                  : { top: `${d.pos * 100}%`, left: `calc(${d.rect.x * 100}% + 10px)`, width: `calc(${d.rect.w * 100}% - 20px)` };
                return (
                  <div
                    key={d.path || 'root'}
                    className="divd"
                    data-d={d.dir}
                    data-a="false"
                    style={st}
                    role="separator"
                    aria-orientation={row ? 'vertical' : 'horizontal'}
                    onPointerDown={(e) => startDividerDrag(e, d.path, d.dir, d.rect)}
                  />
                );
              })}
            {drag && <div className="ghost" style={{ left: drag.x, top: drag.y }}>{s.panes[drag.id]?.title}</div>}
            {pal && (
              <div className="pal">
                <input
                  ref={palIn}
                  value={pal.q}
                  onChange={(e) => setPal({ q: e.target.value, sel: 0 })}
                  onKeyDown={onPalKey}
                  placeholder={ui.palPlaceholder}
                  role="combobox"
                  aria-expanded="true"
                  aria-controls="pal-list"
                  aria-activedescendant={results[pal.sel] ? `pal-${results[pal.sel].id}` : undefined}
                  aria-label={ui.palLabel}
                  autoComplete="off"
                  spellCheck={false}
                />
                <ul id="pal-list" role="listbox" aria-label={ui.palActions}>
                  {results.length === 0 && <li className="none">{ui.palNone}</li>}
                  {results.map((a, i) => (
                    <li
                      key={a.id}
                      id={`pal-${a.id}`}
                      role="option"
                      aria-selected={i === pal.sel}
                      onPointerEnter={() => setPal((p) => p && { ...p, sel: i })}
                      onClick={() => runPal(a)}
                    >
                      <span>
                        {a.label}
                        {a.plugin && <em>plugin</em>}
                      </span>
                      <small>{a.keys}</small>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            {git !== null && (
              <div className="gitv" role="region" aria-label={ui.gitLabel}>
                <div className="gitv-h">
                  <b>main</b>
                  <span>{ui.gitMeta.replace('{n}', String(GIT_FILES.length))}</span>
                  <button type="button" onClick={closeOverlay}>Esc</button>
                </div>
                <div className="gitv-b">
                  <div className="gitv-f">
                    {GIT_FILES.map((f, i) => (
                      <button key={f.name} type="button" aria-current={i === git} onClick={() => setGit(i)}>
                        <span>{f.name}</span>
                        <span className="m">{f.stat}</span>
                      </button>
                    ))}
                  </div>
                  <div className="gitv-d" tabIndex={0} aria-label={ui.diffOf.replace('{f}', GIT_FILES[git].name)}>
                    {GIT_FILES[git].diff.map(([c, t], i) => (
                      <div className={c} key={i}>{t || ' '}</div>
                    ))}
                  </div>
                </div>
              </div>
            )}
            {toast && <div className="toast" role="status">{toast}</div>}
          </div>
        </div>
        <div className="tools">
          {toolBtns.map((t) => (
            <button
              key={t}
              type="button"
              className="tool"
              aria-pressed={t === 'bcast' ? s.bcast : t === 'zoom' ? zoomed !== null : undefined}
              onClick={() => {
                act(toolAct[t] ?? t);
                if (t !== 'palette' && t !== 'git') focusWin();
              }}
            >
              {toolMeta[t][0]}
              {toolMeta[t][1] && <kbd>{toolMeta[t][1].replace('Ctrl+Shift+', '⌃⇧')}</kbd>}
            </button>
          ))}
        </div>
      </div>
    </LazyMotion>
  );
}
