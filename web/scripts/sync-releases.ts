import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { buildArchive } from '../src/lib/archive.ts';
import current from '../src/data/release.json' with { type: 'json' };
import { site } from '../src/config/site.ts';

const endpoint = 'repos' + new URL(site.repository).pathname + '/releases?per_page=100';
const pages = execFileSync('gh', ['api', '--paginate', '--slurp', endpoint], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
});
const archive = buildArchive(JSON.parse(pages).flat());
const stable = archive.find(entry => entry.tag === current.tag);
if (!stable || ![current.checksums, ...current.packages.map(pkg => pkg.file)].every(file => stable.files.includes(file))) {
  throw new Error('The current release does not match the published installers');
}
writeFileSync(new URL('../src/data/releases.json', import.meta.url), JSON.stringify(archive, null, 2) + '\n');
console.log(`Saved ${archive.length} stable releases`);
