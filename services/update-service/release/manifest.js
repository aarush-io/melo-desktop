#!/usr/bin/env node
// Gets a beta's files ready for the private builds repository, run by the release
// workflow's publish job:
//
//   node release/manifest.js <folder> <tag> <builds repo> <changelog>
//
// It renames the files to names GitHub keeps as they are, writes latest.json (the file
// Melo's updater reads, in the shape Tauri expects) and SHA256SUMS.txt, and writes the
// release notes, taken from the changelog, to notes.md beside the folder.

import { createHash } from "node:crypto";
import { readdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

/** A file name as GitHub keeps it: anything but letters, digits, dot, dash and underscore becomes a dot. */
export function safeName(name) {
  return name.replace(/[^A-Za-z0-9._-]/g, ".");
}

/** The section of the changelog for one version, without its heading. */
export function notesFor(changelog, version) {
  const lines = changelog.split("\n");
  const start = lines.findIndex((l) => l.trim() === `## ${version}`);
  if (start < 0) return "See CHANGELOG.md for what's new.";
  const end = lines.findIndex((l, i) => i > start && l.startsWith("## "));
  return lines
    .slice(start + 1, end < 0 ? undefined : end)
    .join("\n")
    .trim();
}

/** Which update package serves which systems, by file name. */
const PACKAGES = [
  { test: /\.AppImage$/, keys: ["linux-x86_64", "linux-x86_64-appimage"] },
  { test: /-setup\.exe$/, keys: ["windows-x86_64", "windows-x86_64-nsis"] },
  {
    test: /\.app\.tar\.gz$/,
    keys: ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"],
  },
];

/**
 * latest.json for the files in a release. `files` maps each file name to its contents
 * (only the .sig files are read).
 */
export function manifest({ version, notes, tag, repo, files, date = new Date() }) {
  const platforms = {};
  for (const name of Object.keys(files)) {
    const kind = PACKAGES.find((p) => p.test.test(name));
    if (!kind) continue;
    const signature = files[`${name}.sig`];
    if (signature === undefined) throw new Error(`${name} has no signature; is the update key set?`);
    for (const key of kind.keys) {
      platforms[key] = {
        signature: signature.toString().trim(),
        url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(name)}`,
      };
    }
  }
  for (const needed of ["linux-x86_64", "windows-x86_64", "darwin-aarch64"]) {
    if (!platforms[needed]) throw new Error(`no update package for ${needed}`);
  }
  return { version, notes, pub_date: date.toISOString(), platforms };
}

function main([folder, tag, repo, changelogPath]) {
  if (!folder || !/^v\d+\.\d+\.\d+-/.test(tag ?? "") || !repo || !changelogPath) {
    console.error("usage: node release/manifest.js <folder> <beta tag> <builds repo> <changelog>");
    process.exit(1);
  }
  const version = tag.slice(1);
  // Tauri names the macOS update package Melo.app.tar.gz; give it the version too.
  for (const name of readdirSync(folder)) {
    let renamed = name.replace(/^Melo\.app\.tar\.gz/, `Melo_${version}_universal.app.tar.gz`);
    renamed = safeName(renamed);
    if (renamed !== name) renameSync(join(folder, name), join(folder, renamed));
  }
  const names = readdirSync(folder).sort();
  const files = Object.fromEntries(
    names.map((n) => [n, n.endsWith(".sig") ? readFileSync(join(folder, n), "utf8") : null]),
  );
  const notes = notesFor(readFileSync(changelogPath, "utf8"), version);
  const latest = manifest({ version, notes, tag, repo, files });
  writeFileSync(join(folder, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
  const sums = names
    .filter((n) => !n.endsWith(".sig"))
    .map((n) => `${createHash("sha256").update(readFileSync(join(folder, n))).digest("hex")}  ${n}`);
  writeFileSync(join(folder, "SHA256SUMS.txt"), `${sums.join("\n")}\n`);
  writeFileSync(join(dirname(folder), "notes.md"), `${notes}\n`);
  console.log(`latest.json for ${version}: ${Object.keys(latest.platforms).join(", ")}`);
}

if (process.argv[1] && import.meta.url === new URL(`file://${process.argv[1]}`).href) {
  main(process.argv.slice(2));
}
