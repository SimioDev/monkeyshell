import { useState } from 'react';

type Crate = { name: string; note: string; detail: string };

export default function CrateMap({ crates, hint, label }: { crates: Crate[]; hint: string; label: string }) {
  const [i, setI] = useState(0);
  const c = crates[i];
  return (
    <div className="cmap" role="group" aria-label={label}>
      <ul className="cmap-l">
        {crates.map((x, n) => (
          <li key={x.name}>
            <button type="button" data-on={n === i} aria-pressed={n === i} onMouseEnter={() => setI(n)} onFocus={() => setI(n)} onClick={() => setI(n)}>
              <span className="cmap-b" aria-hidden="true">{n === crates.length - 1 ? '└─' : '├─'}</span>
              <span className="cmap-n">{x.name}</span>
              <span className="cmap-o">{x.note}</span>
            </button>
          </li>
        ))}
      </ul>
      <div className="cmap-d" aria-live="polite">
        <p className="cmap-h">{hint}</p>
        <p className="cmap-t">{c.name}</p>
        <p className="cmap-p">{c.detail}</p>
      </div>
    </div>
  );
}
