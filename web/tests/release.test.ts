import assert from 'node:assert/strict';
import test from 'node:test';
import data from '../src/data/release.json' with { type: 'json' };
import { assetUrl, packageCommand, packagesFor, parseRelease, type ReleaseData } from '../src/lib/release.ts';

const release = parseRelease(data);

test('verified release generates exact asset URLs and matching commands', () => {
  assert.equal(release.tag, 'v0.2.10');
  assert.equal(release.packages.length, 6);
  for (const pkg of release.packages) {
    assert.equal(assetUrl(release.tag, pkg.file), `https://github.com/JoseVale99/weft-term/releases/download/v0.2.10/${pkg.file}`);
    assert.ok(packageCommand(pkg).includes(pkg.file));
  }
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
