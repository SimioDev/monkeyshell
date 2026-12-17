import { Fragment, useMemo, useState } from 'react';

export type KeyRow = { id?: string; action: string; combos: string[][] };
type Ui = Record<string, string>;

const KB: string[][] = [
  ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '-', '='],
  ['Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P'],
  ['A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L'],
  ['Shift', 'Z', 'X', 'C', 'V', 'B', 'N', 'M'],
  ['Ctrl', 'Alt', 'Space'],
];
const NAV = ['PageUp', 'PageDown', '←', '↑', '↓', '→'];
const ARROWS = ['←', '↑', '↓', '→'];

function lit(row: KeyRow | undefined) {
  const s = new Set<string>();
  if (!row) return s;
  for (const c of row.combos) for (const k of c) (k === 'Arrows' ? ARROWS : [k]).forEach((x) => s.add(x.toUpperCase()));
  return s;
}

export default function KeyFilter({ rows, ui }: { rows: KeyRow[]; ui: Ui }) {
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const shown = useMemo(() => {
    const n = q.trim().toLowerCase();
    if (!n) return rows;
    return rows.filter((r) => (r.action + ' ' + r.combos.map((c) => c.join(' ')).join(' ')).toLowerCase().includes(n));
  }, [q, rows]);
  const cur = rows.find((r) => r.action === sel);
  const on = lit(cur);
  const key = (k: string) => (
    <span key={k} className="kb-k" data-on={on.has(k.toUpperCase())} data-w={k.length > 3 ? k.toLowerCase() : undefined}>
      {k}
    </span>
  );
  return (
    <div className="keys-grid">
      <div className="keys">
        <label className="kf">
          <span className="vh">{ui.filterLabel}</span>
          <input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={ui.placeholder} autoComplete="off" spellCheck={false} />
        </label>
        <p className="kc" role="status" aria-live="polite">
          {q ? ui.countOf.replace('{n}', String(shown.length)).replace('{total}', String(rows.length)) : ui.count.replace('{n}', String(rows.length))}
        </p>
        <table>
          <thead>
            <tr><th scope="col">{ui.action}</th><th scope="col">{ui.keysCol}</th></tr>
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr
                key={r.action}
                tabIndex={0}
                data-sel={sel === r.action}
                onMouseEnter={() => setSel(r.action)}
                onFocus={() => setSel(r.action)}
                onClick={() => setSel(r.action)}
              >
                <td data-l={ui.action}>{r.action}</td>
                <td data-l={ui.keysCol}>
                  {r.combos.map((c, i) => (
                    <Fragment key={i}>
                      {i > 0 && <span className="grp">{ui.or}</span>}
                      {c.map((k) => <kbd key={k}>{k}</kbd>)}
                    </Fragment>
                  ))}
                </td>
              </tr>
            ))}
            {shown.length === 0 && (
              <tr><td colSpan={2}>{ui.none.replace('{q}', q)}</td></tr>
            )}
          </tbody>
        </table>
      </div>
      <aside className="kb" aria-label={ui.panelPress}>
        <p className="kb-t">{ui.panelPress}</p>
        <p className="kb-a" aria-live="polite">{cur ? cur.action : ui.panelPick}</p>
        <div className="kb-caps" aria-hidden="true">
          {cur ? cur.combos[0].map((k) => <kbd key={k}>{k}</kbd>) : <kbd>?</kbd>}
        </div>
        <div className="kb-board" aria-hidden="true">
          {KB.map((r, i) => <div className="kb-r" key={i}>{r.map(key)}</div>)}
          <div className="kb-r kb-nav">{NAV.map(key)}</div>
        </div>
        <p className="kb-h">{ui.panelHint}</p>
      </aside>
    </div>
  );
}
