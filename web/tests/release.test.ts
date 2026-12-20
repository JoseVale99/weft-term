import assert from 'node:assert/strict';
import test from 'node:test';
import data from '../src/data/release.json' with { type: 'json' };
import { assetUrl, packageCommand, packagesFor, parseRelease, type ReleaseData } from '../src/lib/release.ts';

const release = parseRelease(data);

test('verified release generates exact asset URLs and matching commands', () => {
  assert.match(release.tag, /^v\d+\.\d+\.\d+$/);
  assert.equal(release.packages.length, 6);
  for (const pkg of release.packages) {
    assert.ok(pkg.file.includes(release.tag.slice(1)));
    assert.equal(assetUrl(release.tag, pkg.file), `https://github.com/JoseVale99/weft-term/releases/download/${release.tag}/${pkg.file}`);
    assert.ok(packageCommand(pkg).includes(pkg.file));
  }
});

test('one stable release and four predecessors roll forward in numeric order', async () => {
  const { buildArchive, previousReleases } = await import('../src/lib/archive.ts');
  const releases = ['v0.2.9','v1.0.0','v0.2.10','v0.2.7','v0.2.8','v1.0.1','v0.2.6'].map(tag_name => ({
    tag_name, published_at: '2026-12-20T00:00:00Z', draft: false, prerelease: false, assets: [],
  }));
  const archive = buildArchive(releases);
  assert.equal(archive[0].tag, 'v1.0.1');
  assert.equal(archive.length, 5);
  assert.deepEqual(previousReleases(archive, archive[0].tag).map(r => r.tag),
    ['v1.0.0', 'v0.2.10', 'v0.2.9', 'v0.2.8']);
});

test('cleanup preserves the latest five, GitHub drafts, previews and unrelated releases', async () => {
  const { buildArchive, expiredReleases } = await import('../src/lib/archive.ts');
  const stable = ['v1.0.1', 'v1.0.0', 'v0.2.10', 'v0.2.9', 'v0.2.8', 'v0.2.7'].map(tag_name => ({
    tag_name, draft: false, prerelease: false, published_at: '2026-12-20T00:00:00Z',
    assets: ['SHA256SUMS', `Weft_${tag_name.slice(1)}_amd64.deb`].map(name => ({ name, state: 'uploaded' })),
  }));
  const all = [...stable, { ...stable[0], tag_name: 'v0.1.1', draft: true },
    { ...stable[0], tag_name: 'v0.1.2', prerelease: true }, { ...stable[0], tag_name: 'native-0.1.0' }];
  const catalog = buildArchive(all);
  assert.deepEqual(expiredReleases(all, catalog).map(r => r.tag_name), ['v0.2.7']);
  assert.deepEqual(expiredReleases(all, catalog.slice(1)), []);
  assert.deepEqual(expiredReleases(all, [...catalog].reverse()), []);
  catalog[0].files = [];
  assert.deepEqual(expiredReleases(all, catalog), []);
});

test('an absent package produces no download entry', () => {
  const linuxOnly: ReleaseData = { tag: 'v1.0.0', packages: release.packages.filter(({ os }) => os === 'linux') };
  assert.deepEqual(packagesFor(linuxOnly, 'windows'), []);
  assert.deepEqual(packagesFor(linuxOnly, 'macos'), []);
});

test('an empty catalog is valid only without a version', () => {
  assert.deepEqual(parseRelease({ tag: '', packages: [] }), { tag: '', packages: [] });
  assert.throws(() => parseRelease({ tag: '', packages: release.packages }), /verified release/);
});

test('invalid and duplicate packages fail during validation', () => {
  assert.throws(() => parseRelease({ tag: 'latest', packages: [] }), /stable release tag/);
  assert.throws(() => parseRelease({ tag: 'v1.0.0', packages: [release.packages[0], release.packages[0]] }), /Duplicate/);
  assert.throws(() => parseRelease({ tag: 'v1.0.0', packages: [{ ...release.packages[0], file: '../secret' }] }), /file/);
});

test('archive preserves legacy packages and skips drafts, previews and unrelated files', async () => {
  const { buildArchive } = await import('../src/lib/archive.ts');
  const files = ['Weft_0.1.5_universal.dmg', 'Weft_0.1.5_x64_en-US.msi', 'SHA256SUMS'];
  const stable = {
    tag_name: 'v0.1.5', published_at: '2026-12-14T18:37:56Z', draft: false, prerelease: false,
    assets: [...files, 'native-alpha.tar.gz', 'Weft_0.1.6_x64-setup.exe'].map(name => ({ name, state: 'uploaded' })),
  };
  const result = buildArchive([stable, { ...stable, draft: true }, { ...stable, prerelease: true },
    { ...stable, tag_name: 'native-0.1.5' }, { ...stable, tag_name: 'v0.1.10', assets: [] }]);
  assert.deepEqual(result.map(r => r.tag), ['v0.1.10', 'v0.1.5']);
  assert.deepEqual(result[1].files.sort(), files.sort());
  assert.deepEqual(result[0].files, []);
});
