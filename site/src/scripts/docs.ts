const status = document.getElementById('copy-status');
let statusTimer = 0;
const announce = (msg: string) => {
  if (!status) return;
  status.textContent = '';
  window.clearTimeout(statusTimer);
  statusTimer = window.setTimeout(() => (status.textContent = msg), 30);
};

async function writeClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
  }
}

document.addEventListener('click', async (e) => {
  const target = e.target as HTMLElement;
  const btn = target.closest<HTMLButtonElement>('[data-copy]');
  if (btn) {
    const pre = btn.closest('figure')?.querySelector('pre');
    if (!pre) return;
    await writeClipboard(pre.textContent ?? '');
    btn.dataset.state = 'done';
    btn.textContent = btn.dataset.done ?? '';
    announce(status?.dataset.msg ?? '');
    window.setTimeout(() => {
      btn.dataset.state = '';
      btn.textContent = btn.dataset.label ?? '';
    }, 1800);
    return;
  }
  const hash = target.closest<HTMLAnchorElement>('[data-hash]');
  if (hash) {
    const url = new URL(hash.getAttribute('href')!, location.href).href;
    history.replaceState(null, '', url);
    void writeClipboard(url);
    announce(status?.dataset.link ?? '');
  }
});

const toc = Array.from(document.querySelectorAll<HTMLAnchorElement>('[data-toc]'));
if (toc.length && 'IntersectionObserver' in window) {
  const byId = new Map(toc.map((a) => [a.dataset.toc!, a]));
  const visible = new Set<string>();
  const order = toc.map((a) => a.dataset.toc!);
  const mark = () => {
    const first = order.find((id) => visible.has(id));
    toc.forEach((a) => a.removeAttribute('aria-current'));
    const id = first ?? [...order].reverse().find((i) => (document.getElementById(i)?.getBoundingClientRect().top ?? 1) < 120);
    if (id) byId.get(id)?.setAttribute('aria-current', 'true');
  };
  const io = new IntersectionObserver(
    (entries) => {
      for (const en of entries) (en.isIntersecting ? visible.add(en.target.id) : visible.delete(en.target.id));
      mark();
    },
    { rootMargin: '-80px 0px -60% 0px' },
  );
  order.forEach((id) => {
    const el = document.getElementById(id);
    if (el) io.observe(el);
  });
}

const km = document.querySelector<HTMLElement>('[data-keymap]');
if (km) {
  const label = km.querySelector<HTMLElement>('.kfilter');
  const input = km.querySelector<HTMLInputElement>('[data-filter]')!;
  const rows = Array.from(km.querySelectorAll<HTMLTableRowElement>('tbody tr[data-q]'));
  const empty = km.querySelector<HTMLTableRowElement>('[data-empty]')!;
  const count = km.querySelector<HTMLElement>('[data-count]')!;
  label?.removeAttribute('hidden');
  const apply = () => {
    const q = input.value.trim().toLowerCase();
    let n = 0;
    for (const r of rows) {
      const hit = !q || r.dataset.q!.includes(q);
      r.hidden = !hit;
      if (hit) n++;
    }
    empty.hidden = n !== 0;
    const tpl = empty.querySelector<HTMLElement>('[data-tpl]');
    if (tpl) tpl.textContent = (tpl.dataset.tpl ?? '').replace('{q}', input.value.trim());
    count.textContent = q
      ? count.dataset.of!.replace('{n}', String(n)).replace('{total}', count.dataset.total!)
      : count.dataset.all!.replace('{n}', count.dataset.total!);
  };
  input.addEventListener('input', apply);
}
