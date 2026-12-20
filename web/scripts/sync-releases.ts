import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { buildArchive } from '../src/lib/archive.ts';
import current from '../src/data/release.json' with { type: 'json' };
import { site } from '../src/config/site.ts';

const endpoint = 'repos' + new URL(site.repository).pathname + '/releases?per_page=100';
const pages = execFileSync('gh', ['api', '--paginate', '--slurp', endpoint], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
});
const releases = JSON.parse(pages).flat();
const archive = buildArchive(releases);
const stable = archive[0];
if (!stable || (process.env.EXPECTED_TAG && stable.tag !== process.env.EXPECTED_TAG)
    || stable.tag.localeCompare(current.tag, 'en', { numeric: true }) < 0) {
  throw new Error('Expected the newest stable version. Refusing a stale release or downgrade.');
}
const updated = {
  ...current, tag: stable.tag,
  packages: current.packages.map(pkg => ({
    ...pkg, file: pkg.file.replace(current.tag.slice(1), stable.tag.slice(1)),
  })),
};
if (![updated.checksums, ...updated.packages.map(pkg => pkg.file)].every(file => stable.files.includes(file))) {
  throw new Error('The new release does not match the published installers');
}
writeFileSync(new URL('../src/data/release.json', import.meta.url), JSON.stringify(updated, null, 2) + '\n');
writeFileSync(new URL('../src/data/releases.json', import.meta.url), JSON.stringify(archive, null, 2) + '\n');
console.log(`Saved ${archive.length} stable releases`);

if (process.env.ARCHIVE_OLD === 'true') {
  if (!process.env.EXPECTED_TAG || process.env.GITHUB_REPOSITORY !== new URL(site.repository).pathname.slice(1)) {
    throw new Error('Archiving requires the release workflow and an expected tag');
  }
  const keep = new Set(archive.map(entry => entry.tag));
  for (const r of releases) {
    if (r.draft || r.prerelease || !/^v\d+\.\d+\.\d+$/.test(r.tag_name) || keep.has(r.tag_name)) continue;
    const resource = `repos/${process.env.GITHUB_REPOSITORY}/releases/${r.id}`;
    const result = execFileSync('gh', ['api', resource, '-X', 'PATCH', '-F', 'draft=true'], {encoding: 'utf8'});
    if (!JSON.parse(result).draft) throw new Error(`Could not archive ${r.tag_name}`);
    console.log(`Archived ${r.tag_name} as a draft`);
  }
}
