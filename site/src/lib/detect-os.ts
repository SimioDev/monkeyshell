export type DetectedOs = 'linux' | 'windows' | 'macos' | 'mobile';
export type DetectedFlavor = 'android' | 'ios' | 'ipados' | 'chromeos' | null;
export type DetectedArch = 'x64' | 'arm64' | null;

export interface Hints {
  uaPlatform?: string;
  ua?: string;
  navPlatform?: string;
  touchPoints?: number;
  uaMobile?: boolean;
  arch?: string;
  bitness?: string;
}

export interface Detected {
  os: DetectedOs;
  flavor: DetectedFlavor;
  arch: DetectedArch;
  guessed: boolean;
}

const has = (s: string, re: RegExp) => re.test(s);

function archOf(h: Hints, ua: string): DetectedArch {
  const a = (h.arch ?? '').toLowerCase();
  const b = h.bitness ?? '';
  if (a === 'arm') return b === '32' ? null : 'arm64';
  if (a === 'x86') return b === '32' ? null : 'x64';
  if (has(ua, /aarch64|arm64|armv8/)) return 'arm64';
  if (has(ua, /x86_64|x64|win64|amd64|wow64/)) return 'x64';
  return null;
}

export function detect(h: Hints): Detected {
  const p = (h.uaPlatform ?? '').toLowerCase();
  const ua = (h.ua ?? '').toLowerCase();
  const np = (h.navPlatform ?? '').toLowerCase();
  const touch = h.touchPoints ?? 0;
  const arch = archOf(h, ua);

  if (p === 'ios' || has(ua, /iphone|ipod/)) return { os: 'mobile', flavor: 'ios', arch: null, guessed: false };
  if (has(ua, /ipad/) || (np === 'macintel' && touch > 1)) return { os: 'mobile', flavor: 'ipados', arch: null, guessed: false };
  if (p === 'android' || has(ua, /android/)) return { os: 'mobile', flavor: 'android', arch: null, guessed: false };
  if (p === 'chrome os' || p === 'chromeos' || has(ua, /\bcros\b/)) return { os: 'linux', flavor: 'chromeos', arch, guessed: false };
  if (p === 'windows' || has(ua, /windows nt|win32|win64/) || np.startsWith('win')) return { os: 'windows', flavor: null, arch, guessed: false };
  if (p === 'macos' || has(ua, /mac os x|macintosh/) || np.startsWith('mac')) return { os: 'macos', flavor: null, arch, guessed: false };
  if (p === 'linux' || has(ua, /linux|x11|ubuntu|fedora|debian/) || np.startsWith('linux')) return { os: 'linux', flavor: null, arch, guessed: false };
  if (h.uaMobile === true) return { os: 'mobile', flavor: null, arch: null, guessed: true };
  return { os: 'linux', flavor: null, arch: null, guessed: true };
}

interface UaData {
  platform?: string;
  mobile?: boolean;
  getHighEntropyValues?: (keys: string[]) => Promise<{ architecture?: string; bitness?: string }>;
}

export function hintsFromNavigator(nav: Navigator): Hints {
  const data = (nav as Navigator & { userAgentData?: UaData }).userAgentData;
  return {
    uaPlatform: data?.platform,
    ua: nav.userAgent,
    navPlatform: nav.platform,
    touchPoints: nav.maxTouchPoints,
    uaMobile: data?.mobile,
  };
}

export async function refineWithHints(nav: Navigator, base: Hints): Promise<Hints> {
  const data = (nav as Navigator & { userAgentData?: UaData }).userAgentData;
  if (!data?.getHighEntropyValues) return base;
  try {
    const v = await data.getHighEntropyValues(['architecture', 'bitness']);
    return { ...base, arch: v.architecture, bitness: v.bitness };
  } catch {
    return base;
  }
}
