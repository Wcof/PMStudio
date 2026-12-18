// 只向 CLI 传入原始问题。历史标签仅用于事后对照，不进入检索请求。
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const binary = process.env.PM_STUDIO_BIN || join(root, 'target/debug/pm-studio');
const registry = JSON.parse(readFileSync(join(root, 'methods/registry.json'), 'utf8'));
const aliases = new Map();
for (const method of registry) {
  for (const alias of method.inputs.filter(input => input.startsWith('pm-'))) {
    if (aliases.has(alias)) throw new Error('重复的方法别名 ' + alias);
    aliases.set(alias, method.id);
  }
}

const scenarios = [];
const labels = new Map();
for (const file of readdirSync(import.meta.dirname).filter(name => name.startsWith('pm-') && name.endsWith('.json')).sort()) {
  for (const { id, skills, query } of JSON.parse(readFileSync(join(import.meta.dirname, file), 'utf8'))) {
    const expected = skills.map(skill => aliases.get(skill)).sort();
    if (!query?.trim() || !expected.length || expected.includes(undefined)) throw new Error('无效问题或未映射场景 ' + file + '#' + id);
    if (!labels.has(query)) labels.set(query, new Set());
    labels.get(query).add(JSON.stringify(expected));
    scenarios.push({ file, id, query, expected });
  }
}
if (!scenarios.length) throw new Error('没有找到评估场景');

const rows = scenarios.map(({ file, id, query, expected }) => {
  const response = execFileSync(binary, ['call', 'method_search', '--input', '-'], {
    cwd: root, input: JSON.stringify({ query, limit: 5 }), encoding: 'utf8', timeout: 10000,
  });
  const hits = JSON.parse(response).methods.map(method => method.id);
  return { file, id, expected, hits, ambiguous: labels.get(query).size > 1 };
});

function summarize(group) {
  return {
    total: group.length,
    top1: group.filter(row => row.expected.includes(row.hits[0])).length,
    top5: group.filter(row => row.expected.some(id => row.hits.includes(id))).length,
  };
}

console.log(JSON.stringify({
  version: execFileSync(binary, ['--version'], { encoding: 'utf8' }).trim(),
  all: summarize(rows), distinctLabels: summarize(rows.filter(row => !row.ambiguous)),
  conflictingLabels: summarize(rows.filter(row => row.ambiguous)), rows,
}, null, 2));
