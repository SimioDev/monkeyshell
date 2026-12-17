const bar = document.querySelector<HTMLElement>('[data-cl]');
if (bar) {
  bar.hidden = false;
  const input = bar.querySelector<HTMLInputElement>('[data-q]')!;
  const chips = Array.from(bar.querySelectorAll<HTMLButtonElement>('.chip'));
  const count = bar.querySelector<HTMLElement>('[data-count]')!;
  const none = document.querySelector<HTMLElement>('[data-none]')!;
  const cards = Array.from(document.querySelectorAll<HTMLElement>('[data-release]'));
  const total = Number(count.dataset.total);
  let cat = 'all';
  const apply = () => {
    const q = input.value.trim().toLowerCase();
    let shown = 0;
    for (const card of cards) {
      let cardHits = 0;
      for (const group of card.querySelectorAll<HTMLElement>('[data-cat-group]')) {
        let groupHits = 0;
        for (const li of group.querySelectorAll<HTMLElement>('li')) {
          const hit = (cat === 'all' || li.dataset.cat === cat) && (!q || li.dataset.text!.includes(q));
          li.hidden = !hit;
          if (hit) groupHits++;
        }
        group.hidden = groupHits === 0;
        cardHits += groupHits;
      }
      const filtering = q !== '' || cat !== 'all';
      card.hidden = filtering && cardHits === 0;
      shown += cardHits;
    }
    none.hidden = shown !== 0;
    count.textContent = (count.dataset.tpl ?? '').replace('{n}', String(shown)).replace('{total}', String(total));
  };
  input.addEventListener('input', apply);
  for (const chip of chips) {
    chip.addEventListener('click', () => {
      cat = chip.dataset.cat!;
      chips.forEach((c) => c.setAttribute('aria-pressed', String(c === chip)));
      apply();
    });
  }
}
