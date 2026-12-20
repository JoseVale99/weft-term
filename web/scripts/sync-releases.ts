import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { buildArchive, expiredReleases, type PublishedRelease } from '../src/lib/archive.ts';
import current from '../src/data/release.json' with { type: 'json' };
import { site } from '../src/config/site.ts';

const endpoint = 'repos' + new URL(site.repository).pathname + '/releases?per_page=100';
const pages = execFileSync('gh', ['api', '--paginate', '--slurp', endpoint], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
});
const releases: (PublishedRelease & { id: number })[] = JSON.parse(pages).flat();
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

if (process.env.PRUNE_OLD === 'true') {
  if (process.env.GITHUB_ACTIONS !== 'true' || process.env.GITHUB_REF !== 'refs/tags/' + stable.tag
      || process.env.EXPECTED_TAG !== stable.tag || current.tag !== stable.tag
      || process.env.GITHUB_REPOSITORY !== new URL(site.repository).pathname.slice(1)) {
    throw new Error('Cleanup requires the published catalog and its release workflow');
  }
  for (const r of expiredReleases(releases, archive)) {
    const resource = `repos/${process.env.GITHUB_REPOSITORY}/releases/${r.id}`;
    const live = JSON.parse(execFileSync('gh', ['api', resource], {encoding: 'utf8'}));
    if (live.draft || live.prerelease || live.tag_name !== r.tag_name) throw new Error('Release changed during cleanup');
    execFileSync('gh', ['api', resource, '-X', 'DELETE']);
    console.log(`Removed release ${r.tag_name}, retained Git tag`);
  }
}
