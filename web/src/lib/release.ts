import { site } from '../config/site.ts';

export const packageIds = ['linux-rpm', 'linux-deb', 'linux-appimage', 'windows-exe', 'macos-arm64', 'macos-x86_64'] as const;
export type PackageId = (typeof packageIds)[number];
export type OperatingSystem = 'linux' | 'windows' | 'macos';

export interface ReleasePackage {
  id: PackageId;
  os: OperatingSystem;
  architecture: string;
  format: 'rpm' | 'deb' | 'appimage' | 'exe' | 'dmg';
  file: string;
}

export interface ReleaseData {
  tag: string;
  checksums?: string;
  packages: ReleasePackage[];
}

export function parseRelease(value: unknown): ReleaseData {
  if (typeof value !== 'object' || value === null) throw new Error('Invalid release data');
  const candidate = value as Partial<ReleaseData>;
  if (typeof candidate.tag !== 'string' || !Array.isArray(candidate.packages)) {
    throw new Error('Release tag and package list are required');
  }
  if (candidate.tag && !/^v\d+\.\d+\.\d+$/.test(candidate.tag)) throw new Error('Invalid stable release tag');
  if (!candidate.tag && candidate.packages.length) throw new Error('Packages require a verified release');
  if (candidate.checksums && !candidate.tag) throw new Error('Checksums require a verified release');
  const files = new Set<string>();
  const ids = new Set<string>();
  for (const pkg of candidate.packages) {
    if (!packageIds.includes(pkg.id) || !['linux', 'windows', 'macos'].includes(pkg.os)) {
      throw new Error(`Invalid package identity: ${pkg.id}`);
    }
    if (!['rpm', 'deb', 'appimage', 'exe', 'dmg'].includes(pkg.format)) throw new Error('Invalid package format');
    if (!/^[A-Za-z0-9._-]+$/.test(pkg.file) || !pkg.architecture) throw new Error('Invalid package file');
    if (files.has(pkg.file) || ids.has(pkg.id)) throw new Error('Duplicate package');
    files.add(pkg.file);
    ids.add(pkg.id);
  }
  if (candidate.checksums && !/^[A-Za-z0-9._-]+$/.test(candidate.checksums)) throw new Error('Invalid checksum file');
  return candidate as ReleaseData;
}

export function assetUrl(tag: string, file: string): string {
  return `${site.releases}/download/${encodeURIComponent(tag)}/${encodeURIComponent(file)}`;
}

export function releaseNotesUrl(tag: string): string {
  return `${site.releases}/tag/${encodeURIComponent(tag)}`;
}

export function packagesFor(release: ReleaseData, os: OperatingSystem): ReleasePackage[] {
  return release.packages.filter((pkg) => pkg.os === os);
}

export function packageCommand(pkg: ReleasePackage): string {
  switch (pkg.format) {
    case 'rpm': return `sudo dnf install ./${pkg.file}`;
    case 'deb': return `sudo apt install ./${pkg.file}`;
    case 'appimage': return `chmod +x ${pkg.file} && ./${pkg.file}`;
    case 'exe': return `Start-Process -FilePath .\\${pkg.file}`;
    case 'dmg': return `open ${pkg.file}`;
  }
}
