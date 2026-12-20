export interface PublishedRelease {
  tag_name: string;
  published_at: string;
  draft: boolean;
  prerelease: boolean;
  assets: { name: string; state: string }[];
}

export interface ArchiveEntry {
  tag: string;
  date: string;
  files: string[];
}

const installers = [
  ['linux', 'RPM', /^Weft-[\d.]+-\d+\.x86_64\.rpm$/],
  ['linux', 'DEB', /^Weft_[\d.]+_amd64\.deb$/],
  ['linux', 'AppImage', /^Weft_[\d.]+_amd64\.AppImage$/],
  ['windows', 'EXE', /^Weft_[\d.]+_x64-setup\.exe$/],
  ['windows', 'MSI', /^Weft_[\d.]+_x64_en-US\.msi$/],
  ['macos', 'Apple silicon', /^Weft_[\d.]+_arm64\.dmg$/],
  ['macos', 'Intel', /^Weft_[\d.]+_x86_64\.dmg$/],
  ['macos', 'Universal', /^Weft_[\d.]+_universal\.dmg$/],
] as const;

export function archivedPackages(entry: ArchiveEntry) {
  return installers.flatMap(([os, label, pattern]) => {
    const file = entry.files.find(name => pattern.test(name) &&
      (name.startsWith(`Weft_${entry.tag.slice(1)}_`) || name.startsWith(`Weft-${entry.tag.slice(1)}-`)));
    return file ? [{ os, label, file }] : [];
  });
}

export const releaseLimit = 5;

// Only published stable releases outside the verified catalog can expire.
// Never touch drafts being prepared, previews, or their Git tags.
export function expiredReleases<T extends PublishedRelease>(releases: T[], catalog: ArchiveEntry[]) {
  const expected = buildArchive(releases);
  if (catalog.length !== releaseLimit || catalog.some((entry, i) =>
    entry.tag !== expected[i]?.tag || !entry.files.includes('SHA256SUMS') || !archivedPackages(entry).length
  )) return [];
  const oldest = catalog[releaseLimit - 1].tag;
  return releases.filter(r => !r.draft && !r.prerelease && /^v\d+\.\d+\.\d+$/.test(r.tag_name)
    && r.tag_name.localeCompare(oldest, 'en', { numeric: true }) < 0);
}

export function previousReleases(archive: ArchiveEntry[], tag: string) {
  return tag ? archive.filter(entry => entry.tag.localeCompare(tag, 'en', { numeric: true }) < 0)
    .sort((a, b) => b.tag.localeCompare(a.tag, 'en', { numeric: true }))
    .slice(0, releaseLimit - 1) : [];
}

export function buildArchive(releases: PublishedRelease[]): ArchiveEntry[] {
  return releases
    .filter(r => !r.draft && !r.prerelease && /^v\d+\.\d+\.\d+$/.test(r.tag_name))
    .map(r => {
      const entry = {
        tag: r.tag_name,
        date: new Date(r.published_at).toISOString().slice(0, 10),
        files: r.assets.filter(asset => asset.state === 'uploaded').map(asset => asset.name),
      };
      const files = archivedPackages(entry).map(pkg => pkg.file);
      if (entry.files.includes('SHA256SUMS')) files.push('SHA256SUMS');
      return { ...entry, files };
    })
    .sort((a, b) => b.tag.localeCompare(a.tag, 'en', { numeric: true }))
    .slice(0, releaseLimit);
}
