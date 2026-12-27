import { detect } from '../src/lib/detect-os.ts';

const cases = [
  ['Linux Chrome', { uaPlatform: 'Linux', ua: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36', navPlatform: 'Linux x86_64', touchPoints: 0, uaMobile: false }, { os: 'linux', flavor: null, arch: 'x64' }],
  ['Ubuntu Firefox', { ua: 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0', navPlatform: 'Linux x86_64', touchPoints: 0 }, { os: 'linux', flavor: null, arch: 'x64' }],
  ['Linux ARM Firefox', { ua: 'Mozilla/5.0 (X11; Linux aarch64; rv:133.0) Gecko/20100101 Firefox/133.0', navPlatform: 'Linux aarch64', touchPoints: 0 }, { os: 'linux', flavor: null, arch: 'arm64' }],
  ['Windows 11 Edge', { uaPlatform: 'Windows', ua: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0', navPlatform: 'Win32', touchPoints: 0, uaMobile: false }, { os: 'windows', flavor: null, arch: 'x64' }],
  ['Windows ARM with hints', { uaPlatform: 'Windows', ua: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0', navPlatform: 'Win32', touchPoints: 10, uaMobile: false, arch: 'arm', bitness: '64' }, { os: 'windows', flavor: null, arch: 'arm64' }],
  ['Windows Firefox', { ua: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0', navPlatform: 'Win32' }, { os: 'windows', flavor: null, arch: 'x64' }],
  ['macOS Safari', { ua: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15', navPlatform: 'MacIntel', touchPoints: 0 }, { os: 'macos', flavor: null, arch: null }],
  ['macOS Chrome Apple Silicon with hints', { uaPlatform: 'macOS', ua: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36', navPlatform: 'MacIntel', touchPoints: 0, uaMobile: false, arch: 'arm', bitness: '64' }, { os: 'macos', flavor: null, arch: 'arm64' }],
  ['Android Chrome', { uaPlatform: 'Android', ua: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36', navPlatform: 'Linux armv81', touchPoints: 5, uaMobile: true }, { os: 'mobile', flavor: 'android', arch: null }],
  ['iPhone Safari', { ua: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1', navPlatform: 'iPhone', touchPoints: 5 }, { os: 'mobile', flavor: 'ios', arch: null }],
  ['iPadOS Safari desktop mode', { ua: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15', navPlatform: 'MacIntel', touchPoints: 5 }, { os: 'mobile', flavor: 'ipados', arch: null }],
  ['iPad classic UA', { ua: 'Mozilla/5.0 (iPad; CPU OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1', navPlatform: 'iPad', touchPoints: 5 }, { os: 'mobile', flavor: 'ipados', arch: null }],
  ['ChromeOS', { uaPlatform: 'Chrome OS', ua: 'Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36', navPlatform: 'Linux x86_64', touchPoints: 0, uaMobile: false }, { os: 'linux', flavor: 'chromeos', arch: 'x64' }],
  ['FreeBSD falls back to Linux', { ua: 'Mozilla/5.0 (X11; FreeBSD amd64; rv:133.0) Gecko/20100101 Firefox/133.0', navPlatform: 'FreeBSD amd64' }, { os: 'linux', flavor: null, arch: 'x64' }],
  ['Empty hints fall back to Linux', {}, { os: 'linux', flavor: null, arch: null, guessed: true }],
];

let bad = 0;
for (const [name, hints, want] of cases) {
  const got = detect(hints);
  const ok = Object.entries(want).every(([k, v]) => got[k] === v);
  if (!ok) {
    bad++;
    console.error(`detect-os: ${name}: expected ${JSON.stringify(want)}, got ${JSON.stringify(got)}`);
  }
}
if (bad) {
  console.error(`detect-os test failed with ${bad} problem(s)`);
  process.exit(1);
}
console.log(`detect-os test passed: ${cases.length} user agents`);
