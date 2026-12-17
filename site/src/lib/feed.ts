import { useDocs, localePath, type Lang } from '../i18n';
import { CATEGORIES, formatDate, loadReleases, releaseLinks } from './changelog';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

export function buildFeed(lang: Lang, base: string) {
  const d = useDocs(lang);
  const site = 'https://simiodev.github.io';
  const home = `${site}${localePath(lang, base)}`;
  const ui = d.pick<Record<string, string>>('changelog.ui');
  const cats = d.pick<Record<string, string>>('changelog.categories');
  const summaries = d.pick<Record<string, string>>('changelog.summaries');
  const released = loadReleases().filter((r) => r.released);
  const updated = released.find((r) => r.date)?.date ?? '2026-01-01';
  const entries = released.map((r) => {
    const url = `${home}changelog/${r.slug}/`;
    const links = releaseLinks(r);
    const body = CATEGORIES.map((c) => ({ c, items: r.entries.filter((e) => e.category === c) }))
      .filter((g) => g.items.length)
      .map((g) => `<h3>${esc(cats[g.c])}</h3><ul>${g.items.map((e) => `<li>${e.html}</li>`).join('')}</ul>`)
      .join('');
    const summary = summaries[r.version!];
    return `  <entry>
    <id>${esc(url)}</id>
    <title>MonkeyShell ${esc(r.tag!)}</title>
    <link rel="alternate" type="text/html" href="${esc(url)}"/>${links.release ? `\n    <link rel="related" type="text/html" href="${esc(links.release)}"/>` : ''}
    <updated>${r.date ?? updated}T00:00:00Z</updated>
    <published>${r.date ?? updated}T00:00:00Z</published>${summary ? `\n    <summary>${esc(summary)}</summary>` : ''}
    <content type="html">${esc(body)}</content>
  </entry>`;
  });
  return `<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="${lang}">
  <id>${esc(home)}changelog/</id>
  <title>${esc(ui.feedTitle)}</title>
  <subtitle>${esc(ui.feedSubtitle)}</subtitle>
  <link rel="self" type="application/atom+xml" href="${esc(home)}changelog/feed.xml"/>
  <link rel="alternate" type="text/html" href="${esc(home)}changelog/"/>
  <updated>${updated}T00:00:00Z</updated>
  <author><name>Nestor F. Cabrera</name><uri>https://github.com/SimioDev</uri></author>
${entries.join('\n')}
</feed>
`;
}
