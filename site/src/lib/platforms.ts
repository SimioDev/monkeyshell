export type PlatformStatus = 'stable' | 'experimental' | 'planned';
export type OsFamily = 'linux' | 'windows' | 'macos';

export interface Platform {
  id: string;
  os: OsFamily;
  arch: string;
  status: PlatformStatus;
  published: boolean;
}

export const PLATFORMS: Platform[] = [
  { id: 'linux-x64', os: 'linux', arch: 'x86_64', status: 'stable', published: true },
  { id: 'linux-arm64', os: 'linux', arch: 'aarch64', status: 'planned', published: false },
  { id: 'windows-x64', os: 'windows', arch: 'x64', status: 'experimental', published: true },
  { id: 'windows-arm64', os: 'windows', arch: 'ARM64', status: 'planned', published: false },
  { id: 'macos-arm64', os: 'macos', arch: 'arm64', status: 'experimental', published: true },
  { id: 'macos-x64', os: 'macos', arch: 'x86_64', status: 'experimental', published: true },
];

export const OS_FAMILIES: OsFamily[] = ['linux', 'windows', 'macos'];

const LD_NAMES: Record<OsFamily, string> = {
  linux: 'Linux',
  windows: 'Windows 10, Windows 11',
  macos: 'macOS',
};

export const publishedOs = () => OS_FAMILIES.filter((os) => PLATFORMS.some((p) => p.os === os && p.published));

export const operatingSystemLd = () => publishedOs().map((os) => LD_NAMES[os]).join(', ');

export const REPO = 'https://github.com/SimioDev/monkeyshell';
export const PLATFORMS_DOC = `${REPO}/blob/main/docs/platforms.md`;
export const TESTER_ISSUE = `${REPO}/issues/new?template=tester-windows-macos.yml`;

export const assetLinks = (tag: string) => {
  const version = tag.replace(/^v/, '');
  const dl = `${REPO}/releases/download/${tag}`;
  const tar = `monkeyshell-${tag}-x86_64-linux.tar.gz`;
  const deb = `monkeyshell_${version}_amd64.deb`;
  return {
    tarName: tar,
    debName: deb,
    tar: `${dl}/${tar}`,
    tarSum: `${dl}/${tar}.sha256`,
    deb: `${dl}/${deb}`,
    debSum: `${dl}/${deb}.sha256`,
    windows: [`${dl}/monkeyshell-${tag}-x86_64-windows.zip`],
    macos: [`${dl}/monkeyshell-${tag}-aarch64-macos.zip`, `${dl}/monkeyshell-${tag}-x86_64-macos.zip`],
  };
};
