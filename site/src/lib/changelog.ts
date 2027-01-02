import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export type Category = 'added' | 'changed' | 'fixed' | 'security' | 'deps';
export const CATEGORIES: Category[] = ['added', 'changed', 'fixed', 'security', 'deps'];

export interface Entry {
  category: Category;
  html: string;
  text: string;
}
export interface Release {
  slug: string;
  version: string | null;
  tag: string | null;
  released: boolean;
  date: string | null;
  prev: string | null;
  entries: Entry[];
}

const RELEASE_DATES: Record<string, string> = {
  '0.1.0': '2026-11-28',
  '0.2.0': '2026-11-29',
  '0.3.0': '2026-11-30',
  '0.4.0': '2026-12-17',
  '0.5.0': '2026-12-18',
  '0.5.1': '2026-12-18',
  '0.6.0': '2026-12-18',
  '0.7.0': '2026-12-21',
  '0.7.1': '2026-12-21',
  '0.7.2': '2026-12-21',
  '0.8.0': '2026-12-26',
  '0.9.0': '2026-12-28',
  '0.10.0': '2026-12-30',
  '0.11.0': '2026-12-30',
  '0.12.0': '2027-01-01',
  '0.13.0': '2027-01-02',
};
const ASSET_PREFIX: Record<string, string> = { '0.1.0': 'monkeycode' };
const REPO = 'https://github.com/SimioDev/monkeyshell';

const escapeHtml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const inline = (s: string) =>
  escapeHtml(s)
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2">$1</a>');
const plain = (s: string) => s.replace(/`/g, '');

const OVERRIDES: [RegExp, Category][] = [
  [/^(Pane titles are centered|Ask Claude runs the CLI without tools|The project is now called|`install\.sh` migrates|Profiles save and restore|Malformed `\[terminal\]`)/, 'changed'],
];

function classify(raw: string): { category: Category; text: string } {
  const prefixed = raw.match(/^(Security|Dependencies|CI|Fix):\s+(.*)$/s);
  if (prefixed) {
    const map: Record<string, Category> = { Security: 'security', Dependencies: 'deps', CI: 'deps', Fix: 'fixed' };
    const rest = prefixed[2];
    return { category: map[prefixed[1]], text: rest.charAt(0).toUpperCase() + rest.slice(1) };
  }
  if (/^Known advisories/.test(raw)) return { category: 'security', text: raw };
  for (const [re, category] of OVERRIDES) if (re.test(raw)) return { category, text: raw };
  return { category: 'added', text: raw };
}

let cache: Release[] | null = null;

export function loadReleases(): Release[] {
  if (cache) return cache;
  const file = resolve(process.cwd(), '..', 'CHANGELOG.md');
  const source = readFileSync(file, 'utf8');
  const sections = source.split(/^## /m).slice(1);
  const parsed = sections.map((block) => {
    const [head, ...lines] = block.split('\n');
    const m = head.trim().match(/^(Unreleased|v?(\d+\.\d+\.\d+))(?:\s*[-–]\s*(\d{4}-\d{2}-\d{2}))?$/i);
    if (!m) throw new Error(`CHANGELOG.md: cannot parse heading "## ${head}"`);
    const unreleased = /^unreleased$/i.test(m[1]);
    const version = unreleased ? null : m[2];
    const entries: Entry[] = [];
    let current: string[] | null = null;
    const flush = () => {
      if (!current) return;
      const { category, text } = classify(current.join(' ').trim());
      entries.push({ category, html: inline(text), text: plain(text) });
      current = null;
    };
    for (const line of lines) {
      if (line.startsWith('- ')) {
        flush();
        current = [line.slice(2)];
      } else if (current && /^\s+\S/.test(line)) current.push(line.trim());
      else flush();
    }
    flush();
    return { version, date: m[3] ?? (version ? RELEASE_DATES[version] ?? null : null), entries };
  });
  const versions = parsed.filter((p) => p.version);
  cache = parsed.map((p) => {
    const idx = versions.findIndex((v) => v.version === p.version);
    const prev = p.version ? versions[idx + 1]?.version ?? null : versions[0]?.version ?? null;
    return {
      slug: p.version ? `v${p.version}` : 'unreleased',
      version: p.version,
      tag: p.version ? `v${p.version}` : null,
      released: Boolean(p.version),
      date: p.date,
      prev,
      entries: p.entries,
    };
  });
  return cache;
}

export const latestRelease = () => loadReleases().find((r) => r.released)!;

export function releaseLinks(r: Release) {
  if (!r.tag) {
    const base = latestRelease().tag;
    return { release: null, compare: `${REPO}/compare/${base}...main`, tarball: null, checksum: null };
  }
  const prefix = ASSET_PREFIX[r.version!] ?? 'monkeyshell';
  const name = `${prefix}-${r.tag}-x86_64-linux.tar.gz`;
  return {
    release: `${REPO}/releases/tag/${r.tag}`,
    compare: r.prev ? `${REPO}/compare/v${r.prev}...${r.tag}` : null,
    tarball: `${REPO}/releases/download/${r.tag}/${name}`,
    checksum: `${REPO}/releases/download/${r.tag}/${name}.sha256`,
  };
}

export function formatDate(date: string, lang: string) {
  return new Intl.DateTimeFormat(lang === 'es' ? 'es-ES' : 'en-US', { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(`${date}T00:00:00Z`));
}
