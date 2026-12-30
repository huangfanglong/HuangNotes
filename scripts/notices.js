/**
 * Writes into THIRD_PARTY_NOTICES.md which libraries of others are in the programs, and
 * what their licenses ask to be passed on. To be run when a library was added or updated:
 * `npm run notices`. The part above the mark in that file is written by hand.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';

const root = fileURLToPath(new URL('..', import.meta.url));
const notices = join(root, 'THIRD_PARTY_NOTICES.md');
const MARK = '<!-- From here on written by scripts/notices.js -->';

/** What stands in the repositories of libraries that come without the text of their license. */
const MISSING = [
  [/^@excalidraw\/excalidraw$/, 'Copyright (c) 2020 Excalidraw'],
  [/^@radix-ui\//, 'Copyright (c) 2022 WorkOS'],
  [/^(is-reference|locate-character)$/, 'Copyright (c) Rich Harris'],
  [/^webview2-com(-sys)?$/, 'Copyright (c) 2021 Bill Avery'],
  [/^whatlang$/, 'Copyright (c) 2017 Sergey Potapov'],
];
/** Has a second license only at the top of its code. */
const IN_CODE = { pako: 'lib/zlib/zstream.js' };
/** Has the same license, word for word, as the library that is named here. */
const SAME_AS = { 'alloc-stdlib': 'alloc-no-stdlib' };

/** Where there is a choice, the license that asks for least. One that isn't here is never chosen. */
const EASE = ['Apache-2.0', 'MIT', '0BSD', 'CC0-1.0', 'Zlib', 'ISC', 'BSD-2-Clause', 'BSD-3-Clause', 'Unicode-3.0', 'OFL-1.1'];

/** The licenses that apply out of an expression such as `(MIT OR Apache-2.0) AND Unicode-3.0`. */
function chosen(expression, name) {
  const words = expression.replaceAll('/', ' OR ').match(/[()]|[^\s()]+/g);
  const cost = (all) => all.reduce((sum, id) => sum + (EASE.includes(id) ? EASE.indexOf(id) + 1 : 1000), 0);
  const either = () => {
    let best = both();
    while (words[0] === 'OR') {
      words.shift();
      const other = both();
      if (cost(other) < cost(best)) best = other;
    }
    return best;
  };
  const both = () => {
    let all = one();
    while (words[0] === 'AND') {
      words.shift();
      all = [...all, ...one()];
    }
    return all;
  };
  const one = () => {
    const word = words.shift();
    if (word !== '(') return words[0] === 'WITH' ? [`${word} ${words.splice(0, 2).join(' ')}`] : [word];
    const inside = either();
    words.shift();
    return inside;
  };
  const all = [...new Set(either())];
  if (cost(all) >= 1000) throw new Error(`${name} is under ${expression}. See whether that fits the license of the app.`);
  return all;
}

/** What is linked into the programs as they are built for Windows. Macros only run while building. */
function crates() {
  const target = ['--locked', '--filter-platform', 'x86_64-pc-windows-msvc'];
  const text = execFileSync('cargo', ['metadata', '--format-version', '1', ...target], { cwd: root, maxBuffer: 2 ** 28 });
  const { packages, resolve } = JSON.parse(text);
  const about = new Map(packages.map((each) => [each.id, each]));
  const needs = new Map(resolve.nodes.map((node) => [node.id, node.deps]));
  const isMacro = (id) => about.get(id).targets.some(({ kind }) => kind.includes('proc-macro'));
  const found = new Set(packages.filter(({ name }) => /^huangnotes-(native|server)$/.test(name)).map(({ id }) => id));
  for (const id of found) {
    for (const { pkg, dep_kinds } of needs.get(id)) if (dep_kinds.some(({ kind }) => !kind) && !isMacro(pkg)) found.add(pkg);
  }
  return [...found]
    .map((id) => about.get(id))
    .filter(({ name }) => !name.startsWith('huangnotes-'))
    .map(({ name, license, manifest_path }) => ({ name, license, dir: dirname(manifest_path), deep: true }));
}

/** What is in the page of a server, which is built for that, and in the web clipper. */
async function packages() {
  const page = await build({ root: join(root, 'ui'), logLevel: 'error', build: { write: false } });
  const parts = [page].flat().flatMap(({ output }) => output).flatMap(({ moduleIds = [] }) => moduleIds);
  const folder = /^(?:\0)?(.*[\\/]node_modules[\\/](?:@[^\\/]+[\\/])?[^\\/]+)[\\/]/;
  const dirs = new Set(parts.map((part) => folder.exec(part)?.[1]).filter(Boolean));
  dirs.add(join(root, 'node_modules/@mozilla/readability'));
  return [...dirs].map((dir) => {
    const { name, license, licenses } = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    return { name, license: license?.type ?? license ?? licenses?.map(({ type }) => type).join(' OR ') ?? 'none', dir };
  });
}

const LICENSE = /^(licen[sc]e|copying|notice|copyright|unlicense|third.party.notices)|-licen[sc]e\.txt$/i;
const OTHER = /^(target|tests?|examples|benches|eml|node_modules|\..*)$/;

/** The texts about licenses in a folder, and in what a library brings along further inside. */
function texts(dir, deep, level = 0) {
  const entries = readdirSync(dir, { withFileTypes: true });
  const here = entries.filter((e) => e.isFile() && LICENSE.test(e.name) && !e.name.endsWith('.rs')).map((e) => ({ file: join(dir, e.name), level }));
  const inside = deep && level < 4 ? entries.filter((e) => e.isDirectory() && !OTHER.test(e.name)).flatMap((e) => texts(join(dir, e.name), deep, level + 1)) : [];
  return [...here, ...inside];
}

/**
 * What the list at the top of a repository says of parts by others that are in one of its
 * libraries. A section names the folder it is about, so those of libraries that aren't in the
 * programs are left out. One that names none could be about any of them.
 */
function sections(file, dir) {
  const all = read(file).split(/^## /m).slice(1).map((text) => text.replace(/\n+---\s*$/, '').trim());
  return all.filter((text) => {
    const [head] = text.split('\n');
    return !head.includes('crates/') || head.includes(`crates/${basename(dir)}/`);
  });
}

const read = (file) => readFileSync(file, 'utf8').replace(/^\uFEFF/, '').replaceAll('\r\n', '\n').trim();
const plain = (text) => text.replace(/[^\p{L}\p{N}]+/gu, ' ').trim().toLowerCase();
const GRANT = /permission is hereby granted,? free of charge/i;
const mit = read(join(root, 'node_modules/svelte/LICENSE.md'));
const MIT = mit.slice(mit.search(GRANT));
const APACHE = read(join(root, 'node_modules/typescript/LICENSE.txt'));

/** Who holds the rights, if a text is the license of MIT and nothing else. */
function holders(text) {
  const at = text.search(GRANT);
  if (at < 0 || at > 1500 || !plain(text.slice(at)).startsWith(plain(MIT))) return null;
  if (plain(text.slice(at)).length > plain(MIT).length + 40) return null;
  const lines = text.slice(0, at).split('\n').map((line) => line.replace(/^[\s#*=>-]+|[\s=]+$/g, ''));
  return lines.filter((line) => line && !/^(\(?the\)? )?(mit|expat)( |$)|^\(?mit\)?$|^licen[sc]e(:.*)?$|^copyright notice/i.test(line)).join(' ').replace(/ (?=copyright )/gi, '; ');
}
const isFont = (text) => /SIL OPEN FONT LICENSE\s+Version 1\.1/i.test(text);
const isApache = (text) => /^(copyright .{0,120} )?apache license version 2 0 january 2004/.test(plain(text)) && !GRANT.test(text);

const apache = new Set();
const byHolder = new Map();
const fonts = new Map();
const others = new Map();
const add = (map, key, name) => map.set(key, (map.get(key) ?? new Set()).add(name));

function note({ name, license, dir, deep }, all) {
  const ids = chosen(license, name);
  let found = texts(dir, deep);
  // The libraries of one repository share the texts at its top, also those that have some of their own.
  for (let up = dirname(dir); /[\\/]checkouts[\\/]/.test(up); up = dirname(up)) {
    if (existsSync(join(up, 'LICENSE'))) found = [...found, { file: join(up, 'LICENSE'), level: 0 }];
    const parts = join(up, 'THIRD_PARTY_NOTICES.md');
    if (existsSync(parts)) for (const text of sections(parts, dir)) add(others, text, name);
  }
  if (SAME_AS[name]) found = texts(all.find((each) => each.name === SAME_AS[name]).dir);
  // Some can also be had under the GPL, which isn't chosen.
  const read_ = found.map(({ file, level }) => ({ level, text: read(file), file: relative(dir, file) })).filter(({ text }) => !/GNU GENERAL PUBLIC LICENSE/i.test(text.slice(0, 200)));
  if (IN_CODE[name]) {
    const lines = read(join(dir, IN_CODE[name])).split('\n').map((line) => /^\/\/ ?(.*)/.exec(line)?.[1]);
    const start = lines.findIndex((line) => line !== undefined);
    const end = lines.findIndex((line, at) => at > start && line === undefined);
    read_.push({ level: 0, file: IN_CODE[name], text: lines.slice(start, end).join('\n').trim() });
  }
  const top = read_.filter(({ level }) => !level);
  let open = ids.filter((id) => id !== 'Apache-2.0' && id !== 'MIT' && id !== '0BSD' && id !== 'CC0-1.0');
  if (ids.includes('Apache-2.0')) apache.add(name);
  if (ids.includes('MIT')) {
    const own = top.map(({ text }) => holders(text)).filter((who) => who !== null);
    if (!own.length) own.push(...MISSING.filter(([which]) => which.test(name)).map(([, who]) => who));
    for (const who of own) add(byHolder, who || `The authors of ${name}`, name);
    if (!own.length) open = [...open, 'MIT'];
  }
  const isSpecial = ({ text }) => holders(text) === null && !isApache(text) && !isFont(text);
  const special = top.filter(isSpecial);
  for (const { text } of read_.filter(({ text }) => isFont(text))) add(fonts, text.split('\n')[0], name);
  open = open.filter((id) => id !== 'OFL-1.1' || !read_.some(({ text }) => isFont(text)));
  if (open.length && !read_.some(isSpecial)) throw new Error(`${name} is under ${license}, but its text wasn't found in ${dir}.`);
  if (open.length) for (const { text } of special) add(others, text, name);
  // A notice has to be passed on whatever the license is.
  else for (const { text, file } of special) if (/^(notice|third.party)/i.test(file)) add(others, text, name);
  for (const { text, file, level } of read_) {
    if (!level || isApache(text) || isFont(text)) continue;
    const who = holders(text);
    if (who !== null) add(byHolder, who || `The authors of ${name}`, `${name} (${dirname(file).replaceAll('\\', '/')})`);
    else add(others, text, name);
  }
}

const names = (set) => [...set].sort((a, b) => a.localeCompare(b)).map((name) => `\`${name}\``).join(', ');
/** A text that has blocks itself needs a longer mark around it, or the first of them would end it. */
const block = (text, mark = text.includes('```') ? '````' : '```') => `${mark}text\n${text}\n${mark}`;
const sorted = (map) => [...map].sort(([, a], [, b]) => [...a].sort()[0].localeCompare([...b].sort()[0]));

// The fonts that the app has itself are named by hand.
const all = [...crates(), ...(await packages())].filter(({ name }) => !name.startsWith('@fontsource'));
for (const each of all) note(each, all);

const font = read(join(root, 'node_modules/@fontsource-variable/archivo/LICENSE'));
const written = [
  '## Libraries',
  `The programs for Windows, the page that a server shows and the web clipper contain ${new Set(all.map(({ name }) => name)).size} libraries. Where a library can be had under several licenses, one was chosen.`,
  '### Under the license of MIT',
  sorted(byHolder).map(([who, which]) => `- ${names(which)}: ${who.replace(/([<>*_])/g, '\\$1')}`).join('\n'),
  '### Under the Apache License 2.0',
  `${names(apache)}.`,
  '### Fonts in these libraries, under the SIL Open Font License 1.1',
  sorted(fonts).map(([who, which]) => `- in ${names(which)}: ${who}`).join('\n'),
  '### Under a license of their own',
  ...sorted(others).flatMap(([text, which]) => [`#### ${names(which)}`, block(text)]),
  '## Texts',
  '### MIT',
  block(MIT),
  '### Apache License 2.0',
  block(APACHE),
  '### SIL Open Font License 1.1',
  block(font.slice(font.search(/This Font Software is licensed under/))),
];
const before = read(notices).split(MARK)[0].trim();
writeFileSync(notices, `${[before, MARK, ...written].join('\n\n')}\n`);
console.log(`${all.length} entries: ${byHolder.size} holders under MIT, ${apache.size} libraries under Apache, ${others.size} other texts`);
