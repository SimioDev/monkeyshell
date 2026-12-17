import { readFileSync, readdirSync } from 'node:fs';

const dir = new URL('../src/i18n/', import.meta.url);
const files = readdirSync(dir).filter((f) => f.endsWith('.json'));
const dicts = Object.fromEntries(files.map((f) => [f.replace('.json', ''), JSON.parse(readFileSync(new URL(f, dir), 'utf8'))]));

function flatten(v, prefix = '', out = new Map()) {
  if (Array.isArray(v)) {
    out.set(prefix + '#length', String(v.length));
    v.forEach((x, i) => flatten(x, `${prefix}[${i}]`, out));
  } else if (v && typeof v === 'object') {
    for (const [k, x] of Object.entries(v)) flatten(x, prefix ? `${prefix}.${k}` : k, out);
  } else {
    out.set(prefix, typeof v);
  }
  return out;
}

const langs = Object.keys(dicts);
const maps = Object.fromEntries(langs.map((l) => [l, flatten(dicts[l])]));
let bad = 0;
for (const a of langs) {
  for (const b of langs) {
    if (a === b) continue;
    for (const [k, v] of maps[a]) {
      if (!maps[b].has(k)) {
        console.error(`i18n: key "${k}" exists in ${a} but is missing in ${b}`);
        bad++;
      } else if (k.endsWith('#length') && maps[b].get(k) !== v) {
        console.error(`i18n: list "${k}" has ${v} items in ${a} and ${maps[b].get(k)} in ${b}`);
        bad++;
      }
    }
  }
}
for (const l of langs) {
  for (const [k, v] of maps[l]) {
    if (v === 'string' && /^\s*$/.test(k)) bad++;
  }
}
if (bad) {
  console.error(`i18n check failed with ${bad} problem(s)`);
  process.exit(1);
}
console.log(`i18n check passed: ${langs.join(', ')} share ${maps[langs[0]].size} keys`);
