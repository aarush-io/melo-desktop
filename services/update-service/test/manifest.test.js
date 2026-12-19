import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { manifest, notesFor, safeName } from "../release/manifest.js";

const CHANGELOG = `# Changelog

## Unreleased

## 1.1.0-beta.2

- Fixed the thing.

## 1.1.0-beta.1

- Older.
`;

test("release notes come from the version's changelog section", () => {
  assert.equal(notesFor(CHANGELOG, "1.1.0-beta.2"), "- Fixed the thing.");
  assert.equal(notesFor(CHANGELOG, "1.1.0-beta.1"), "- Older.");
  assert.match(notesFor(CHANGELOG, "9.9.9"), /CHANGELOG/);
});

test("names GitHub would change are changed first", () => {
  assert.equal(safeName("Melo-1.1.0~beta.2-1.x86_64.rpm"), "Melo-1.1.0.beta.2-1.x86_64.rpm");
  assert.equal(safeName("Melo_1.1.0-beta.2_x64-setup.exe"), "Melo_1.1.0-beta.2_x64-setup.exe");
});

test("a manifest needs a signed package for every system", () => {
  const files = {
    "Melo_1.1.0-beta.2_amd64.AppImage": null,
    "Melo_1.1.0-beta.2_amd64.AppImage.sig": "sig-linux\n",
    "Melo_1.1.0-beta.2_x64-setup.exe": null,
    "Melo_1.1.0-beta.2_x64-setup.exe.sig": "sig-win",
    "Melo_1.1.0-beta.2_universal.app.tar.gz": null,
    "Melo_1.1.0-beta.2_universal.app.tar.gz.sig": "sig-mac",
    "Melo_1.1.0-beta.2_amd64.deb": null,
  };
  const m = manifest({ version: "1.1.0-beta.2", notes: "n", tag: "v1.1.0-beta.2", repo: "o/b", files });
  assert.equal(m.platforms["linux-x86_64"].signature, "sig-linux");
  assert.equal(m.platforms["windows-x86_64-nsis"].signature, "sig-win");
  assert.equal(m.platforms["darwin-x86_64"].signature, "sig-mac");
  assert.equal(
    m.platforms["darwin-aarch64"].url,
    "https://github.com/o/b/releases/download/v1.1.0-beta.2/Melo_1.1.0-beta.2_universal.app.tar.gz",
  );
  const unsigned = { ...files };
  delete unsigned["Melo_1.1.0-beta.2_x64-setup.exe.sig"];
  assert.throws(() => manifest({ version: "1", notes: "", tag: "t", repo: "r", files: unsigned }), /signature/);
});

test("the command renames files and writes the manifest, sums and notes", () => {
  const root = mkdtempSync(join(tmpdir(), "melo-release-"));
  const dist = join(root, "dist");
  mkdirSync(dist);
  for (const [name, body] of [
    ["Melo_1.1.0-beta.2_amd64.AppImage", "a"],
    ["Melo_1.1.0-beta.2_amd64.AppImage.sig", "sl"],
    ["Melo_1.1.0-beta.2_x64-setup.exe", "w"],
    ["Melo_1.1.0-beta.2_x64-setup.exe.sig", "sw"],
    ["Melo.app.tar.gz", "m"],
    ["Melo.app.tar.gz.sig", "sm"],
    ["Melo-1.1.0~beta.2-1.x86_64.rpm", "r"],
  ]) {
    writeFileSync(join(dist, name), body);
  }
  writeFileSync(join(root, "CHANGELOG.md"), CHANGELOG);
  const script = new URL("../release/manifest.js", import.meta.url).pathname;
  execFileSync(process.execPath, [script, dist, "v1.1.0-beta.2", "o/b", join(root, "CHANGELOG.md")]);
  const names = readdirSync(dist);
  assert.ok(names.includes("Melo_1.1.0-beta.2_universal.app.tar.gz"));
  assert.ok(names.includes("Melo_1.1.0-beta.2_universal.app.tar.gz.sig"));
  assert.ok(names.includes("Melo-1.1.0.beta.2-1.x86_64.rpm"));
  const latest = JSON.parse(readFileSync(join(dist, "latest.json"), "utf8"));
  assert.equal(latest.version, "1.1.0-beta.2");
  assert.equal(latest.notes, "- Fixed the thing.");
  assert.equal(latest.platforms["darwin-aarch64"].signature, "sm");
  const sums = readFileSync(join(dist, "SHA256SUMS.txt"), "utf8");
  assert.match(sums, /Melo_1\.1\.0-beta\.2_x64-setup\.exe$/m);
  assert.doesNotMatch(sums, /\.sig$/m);
  assert.equal(readFileSync(join(root, "notes.md"), "utf8"), "- Fixed the thing.\n");
});
