import { Fragment, useMemo, useState } from 'react';

export type KeyRow = { action: string; combos: string[][] };

type Ui = Record<string, string>;
export default function KeyFilter({ rows, ui }: { rows: KeyRow[]; ui: Ui }) {
  const [q, setQ] = useState('');
  const shown = useMemo(() => {
    const n = q.trim().toLowerCase();
    if (!n) return rows;
    return rows.filter((r) => (r.action + ' ' + r.combos.map((c) => c.join(' ')).join(' ')).toLowerCase().includes(n));
  }, [q, rows]);
  return (
    <div className="keys">
      <label className="kf">
        <span className="vh">{ui.filterLabel}</span>
        <input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={ui.placeholder} autoComplete="off" spellCheck={false} />
      </label>
      <p className="kc" role="status" aria-live="polite">{q ? ui.countOf.replace('{n}', String(shown.length)).replace('{total}', String(rows.length)) : ui.count.replace('{n}', String(rows.length))}</p>
      <table>
        <thead>
          <tr><th scope="col">{ui.action}</th><th scope="col">{ui.keysCol}</th></tr>
        </thead>
        <tbody>
          {shown.map((r) => (
            <tr key={r.action}>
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
  );
}
