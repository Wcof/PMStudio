import fs from 'node:fs/promises';
import path from 'node:path';
import http from 'node:http';
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { parseArgs, isDeepStrictEqual } from 'node:util';
import { execFileSync } from 'node:child_process';

const hash = bytes => createHash('sha256').update(bytes).digest('hex');

/** Resolve only registered JSON pointers; missing observations never become truthy successes. */
export function evaluateAssertions(testCase, observations) {
  const read = pointer => {
    if (!pointer.startsWith('/')) return undefined;
    let value = observations;
    for (const part of pointer.slice(1).split('/').map(p => p.replace(/~1/g, '/').replace(/~0/g, '~'))) {
      if (value === null || typeof value !== 'object' || !Object.hasOwn(value, part)) return undefined;
      value = value[part];
    }
    return value;
  };
  return Object.fromEntries(testCase.assertions.map(assertion => {
    const left = read(assertion.pointer);
    const right = assertion.operand.kind === 'literal' ? assertion.operand.value : read(assertion.operand.pointer);
    let passed = false;
    if (left !== undefined && right !== undefined) {
      switch (assertion.operator) {
        case 'equal': passed = isDeepStrictEqual(left, right); break;
        case 'not_equal': passed = left !== null && right !== null && !isDeepStrictEqual(left, right); break;
        case 'contains': passed = typeof left === 'string' && typeof right === 'string' ? left.includes(right) : Array.isArray(left) && left.some(value => isDeepStrictEqual(value, right)); break;
        case 'at_least': passed = typeof left === 'number' && typeof right === 'number' && left >= right; break;
        case 'at_most': passed = typeof left === 'number' && typeof right === 'number' && left <= right; break;
        default: throw new Error(`Unsupported assertion: ${assertion.operator}`);
      }
    }
    return [assertion.id, passed];
  }));
}

/** Execute registered UI steps in isolated storage; output observations, never alter project task state. */
export async function runBrowserVerification({ root, manifestPath, outputDir, playwrightModule, channel = 'chromium', check = 'browser_interaction' }) {
  root = await fs.realpath(root);
  const resolve = async relative => {
    const absolute = await fs.realpath(path.resolve(root, relative));
    if (!absolute.startsWith(root + path.sep)) throw new Error(`Path escapes project: ${relative}`);
    return absolute;
  };
  const manifest = JSON.parse(await fs.readFile(await resolve(manifestPath), 'utf8'));
  if (manifest.schema_version !== 3 || manifest.kind !== 'prototype') throw new Error('Register a protocol 3 prototype before execution');
  if (!/^[a-f0-9]{64}$/.test(manifest.verification_digest)) throw new Error('Missing verification contract digest; register the artifact first');
  if (!['browser_interaction', 'business_content', 'accessibility', 'layout'].includes(check)) throw new Error('Visual and business judgement require an actual reviewer; this runner does not approve them');
  const cases = manifest.verification_cases.filter(c => c.check === check);
  if (!cases.length) throw new Error(`No registered cases for ${check}`);
  const identifiers = [...cases.map(c => c.id), ...manifest.prototype_plan.pages.map(p => p.id), ...manifest.prototype_plan.viewports.map(v => v.id), ...cases.flatMap(c => c.steps.filter(step => 'id' in step).map(step => step.id))];
  if (identifiers.some(id => typeof id !== 'string' || !/^[A-Za-z0-9_-]{1,100}$/.test(id))) throw new Error('Invalid case, page, viewport or observation identifier');
  const files = new Map();
  for (const [relative, expected] of Object.entries(manifest.file_digests)) {
    const absolute = await resolve(relative);
    const bytes = await fs.readFile(absolute);
    if (hash(bytes) !== expected) throw new Error(`Artifact changed: ${relative}`);
    files.set(relative, { absolute, bytes });
  }
  const artifactDigest = files.size === 1 ? Object.values(manifest.file_digests)[0] : hash(Buffer.from(JSON.stringify(Object.fromEntries(Object.keys(manifest.file_digests).sort().map(key => [key, manifest.file_digests[key]])))));
  if (artifactDigest !== manifest.artifact_digest) throw new Error('Manifest artifact digest mismatch');
  const artifacts = path.dirname(manifest.path);
  const output = path.resolve(root, outputDir);
  if (!output.startsWith(path.resolve(root, artifacts) + path.sep)) throw new Error('Evidence must be in a new subdirectory of the artifact directory');
  // Re-runs get a new directory, so failed evidence is never silently overwritten.
  await resolve(path.relative(root, path.dirname(output)));
  await fs.mkdir(output);
  const relative = filename => path.relative(root, path.join(output, filename)).split(path.sep).join('/');
  const require = createRequire(path.join(root, 'package.json'));
  const { chromium } = require(playwrightModule || 'playwright');
  let browser;
  const server = http.createServer((request, response) => {
    let file;
    try { file = files.get(decodeURIComponent(new URL(request.url, 'http://localhost').pathname.slice(1))); } catch { response.writeHead(400).end(); return; }
    if (!file) { response.writeHead(404).end(); return; }
    const types = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'application/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png' };
    response.setHeader('Content-Type', types[path.extname(file.absolute)] || 'application/octet-stream');
    response.end(file.bytes);
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const base = `http://127.0.0.1:${server.address().port}`;
  const results = [], errorsByCase = [], failures = [];
  try {
    browser = await chromium.launch({ headless: true, ...(channel === 'chromium' ? {} : { channel }) });
    for (const testCase of cases) {
      const observations = {}, errors = [], attachments = [];
      const viewport = manifest.prototype_plan.viewports[0];
      const first = testCase.steps[0];
      const { fixed_time_ms: fixedTime, timezone_id: timezoneId } = first?.action === 'open' ? first : {};
      const context = await browser.newContext({ viewport: { width: viewport.width, height: viewport.height }, timezoneId, serviceWorkers: 'block', acceptDownloads: true });
      const page = await context.newPage();
      if (fixedTime != null) {
        if (!Number.isSafeInteger(fixedTime) || testCase.steps.some(step => step.action === 'advance_time')) throw new Error('Invalid fixed clock');
        await page.clock.setFixedTime(new Date(fixedTime));
      } else if (testCase.steps.some(step => step.action === 'advance_time')) {
        await page.clock.install({ time: new Date() });
      }
      page.setDefaultTimeout(5000);
      page.setDefaultNavigationTimeout(10000);
      context.on('page', popup => { errors.push(`Unexpected popup: ${popup.url()}`); void popup.close(); });
      page.on('pageerror', error => errors.push(`Page error: ${error.message}`));
      await context.route('**/*', async route => {
        const url = new URL(route.request().url());
        if (url.origin !== base || !files.has(decodeURIComponent(url.pathname.slice(1)))) {
          if (!url.pathname.endsWith('/favicon.ico')) errors.push(`Unregistered resource or route: ${url.pathname}`);
          await route.abort();
        } else await route.continue();
      });
      const open = async id => {
        const target = manifest.prototype_pages[id] || (manifest.prototype_plan.pages.some(p => p.id === id) ? manifest.path : null);
        if (!target) throw new Error(`Unknown page: ${id}`);
        await page.goto(`${base}/${target}`);
      };
      try {
        if (check === 'layout') {
          observations.layout = [];
          for (const target of manifest.prototype_plan.viewports) {
            await page.setViewportSize({ width: target.width, height: target.height });
            for (const planned of manifest.prototype_plan.pages) {
              await open(planned.id);
              const measurement = await page.evaluate(() => ({ width: innerWidth, height: innerHeight, document_width: document.documentElement.scrollWidth }));
              const screenshot = relative(`${testCase.id}-${planned.id}-${target.id}.png`);
              await page.screenshot({ path: path.join(root, screenshot), fullPage: false });
              attachments.push(screenshot);
              observations.layout.push({ page: planned.id, viewport: target.id, ...measurement, screenshot });
              if (measurement.document_width > target.width + 1 || measurement.document_width < target.width) errors.push(`Layout overflow: ${planned.id}/${target.id} ${measurement.document_width}/${target.width}`);
            }
          }
          observations.measured = observations.layout.length;
        } else {
          if (!testCase.steps.length) throw new Error('No registered executable steps');
          observations._execution = [];
          for (const step of testCase.steps) {
            if ('id' in step && Object.hasOwn(observations, step.id)) throw new Error(`Duplicate observation: ${step.id}`);
            switch (step.action) {
              case 'open': await open(step.page); break;
              case 'click': await page.locator(step.selector).click(); break;
              case 'fill': await page.locator(step.selector).fill(step.value); break;
              case 'select': await page.locator(step.selector).selectOption(step.value); break;
              case 'check': await page.locator(step.selector).check(); break;
              case 'press': await page.locator(step.selector).press(step.key); break;
              case 'wait_for': await page.locator(step.selector).waitFor({ state: 'visible' }); break;
              case 'reload': await page.reload(); break;
              case 'advance_time': {
                if (!Number.isSafeInteger(step.milliseconds) || step.milliseconds < 1 || step.milliseconds > 31_536_000_000) throw new Error('Clock advance must be between 1 ms and 365 days');
                const before = await page.evaluate(() => Date.now());
                await page.clock.fastForward(step.milliseconds);
                const after = await page.evaluate(() => Date.now());
                (observations._clock ??= []).push({ before, after, milliseconds: step.milliseconds });
                break;
              }
              case 'observe': {
                const locator = page.locator(step.selector);
                const count = await locator.count();
                const visible = count === 1 && await locator.isVisible();
                const text = count === 1 ? await locator.textContent() : null;
                const attributes = count === 1 ? await locator.evaluate(element => Object.fromEntries(Array.from(element.attributes, a => [a.name, a.value]))) : {};
                const raw = step.storage_key ? await page.evaluate(key => localStorage.getItem(key), step.storage_key) : null;
                const details = count === 1 ? await locator.evaluate(element => {
                  const box = element.getBoundingClientRect();
                  return {
                    focused: document.activeElement === element,
                    value: element.value ?? null,
                    in_viewport: box.top >= 0 && box.left >= 0 && box.bottom <= innerHeight && box.right <= innerWidth,
                  };
                }) : {};
                const observation = { url: new URL(page.url()).pathname, count, visible, text, attributes, storage: raw === null ? null : JSON.parse(raw),
                  ...details, in_viewport: visible && details.in_viewport, enabled: count === 1 && await locator.isEnabled() };
                if (step.screenshot) {
                  const screenshot = relative(testCase.id + '-' + step.id + '.png');
                  await page.screenshot({ path: path.join(root, screenshot), scale: 'css', fullPage: false });
                  attachments.push(screenshot);
                  observation.screenshot = screenshot;
                }
                observations[step.id] = observation;
                break;
              }
              case 'download': {
                const [download] = await Promise.all([page.waitForEvent('download'), page.locator(step.selector).click()]);
                const file = relative(`${testCase.id}-${step.id}.download`);
                await download.saveAs(path.join(root, file));
                const bytes = await fs.readFile(path.join(root, file));
                if (bytes.length > 4 * 1024 * 1024) throw new Error('Download exceeds 4 MiB');
                attachments.push(file);
                observations[step.id] = { filename: download.suggestedFilename(), bytes: bytes.length, text: bytes.toString('utf8') };
                break;
              }
              case 'request_example': {
                const code = await page.locator(step.selector).innerText();
                if (step.language === 'node' || step.language === 'javascript') {
                  // Execute the displayed example only inside an empty browser context. All requests are intercepted.
                  const sandbox = await browser.newContext({ serviceWorkers: 'block' });
                  const requests = [];
                  try {
                    await sandbox.route('**/*', async route => {
                      const request = route.request(), url = new URL(request.url());
                      const query = {};
                      for (const [key, value] of url.searchParams) (query[key] ??= []).push(value);
                      let body = request.postData();
                      if (body !== null) {
                        try { body = JSON.parse(body); }
                        catch { errors.push('Request example body is not valid JSON'); }
                      }
                      requests.push({ method: request.method(), path: url.pathname, query, headers: request.headers(), body });
                      await route.fulfill({ status: 200, contentType: 'application/json', body: '{"data":[]}' });
                    });
                    const examplePage = await sandbox.newPage();
                    const timer = setTimeout(() => { void sandbox.close(); }, 5000);
                    try { await examplePage.evaluate(async source => { await new Function(`return (async () => {${source}\n})()` )(); }, code); }
                    finally { clearTimeout(timer); }
                    if (requests.length !== 1) throw new Error('Example must make exactly one request');
                    observations[step.id] = requests[0];
                  } finally { await sandbox.close(); }
                } else {
                  const parser = fileURLToPath(new URL('./request-example.py', import.meta.url));
                  observations[step.id] = JSON.parse(execFileSync('python3', ['-I', parser], { input: JSON.stringify({ language: step.language, code }), encoding: 'utf8', stdio: 'pipe', timeout: 5000, maxBuffer: 1024 * 1024 }));
                }
                break;
              }
              default: throw new Error(`Unsupported step: ${step.action}`);
            }
            observations._execution.push(step);
          }
        }
      } catch (error) { errors.push(error.message); }
      finally { await context.close(); }
      const log = { schema_version: 1, target_digest: manifest.artifact_digest, verification_digest: manifest.verification_digest, executor: 'pm-studio-browser', case_id: testCase.id, observations, errors, attachments };
      const logfile = relative(`${testCase.id}.observations.json`);
      await fs.writeFile(path.join(root, logfile), JSON.stringify(log, null, 2));
      const actual = evaluateAssertions(testCase, observations);
      results.push({ case_id: testCase.id, actual, evidence: [logfile] });
      // Keep observed values and raw expectations in the local evidence and manifest.
      for (const { id, pointer, operator } of testCase.assertions) {
        if (actual[id] !== testCase.expected[id]) {
          failures.push({ case_id: testCase.id, assertion_id: id, pointer, operator,
            expected: testCase.expected[id], actual: actual[id], evidence: logfile });
        }
      }
      errorsByCase.push({ case_id: testCase.id, errors });
    }
    for (const [file, expected] of Object.entries(manifest.file_digests)) {
      if (hash(await fs.readFile(await resolve(file))) !== expected) throw new Error(`Artifact changed during execution: ${file}`);
    }
    const passed = results.every((result, index) => isDeepStrictEqual(result.actual, cases[index].expected) && errorsByCase[index].errors.length === 0);
    const reportfile = relative(`${check}.json`);
    await fs.writeFile(path.join(root, reportfile), JSON.stringify({ schema_version: 2, target_digest: manifest.artifact_digest, verification_digest: manifest.verification_digest, executor: 'pm-studio-browser', check, results }, null, 2));
    const report = { target_digest: manifest.artifact_digest, executor: 'pm-studio-browser', check, status: passed ? 'passed' : 'failed', evidence: [reportfile], limitations: ['只证明登记步骤和断言；不替代业务完整性与视觉审查'] };
    await fs.writeFile(path.join(output, 'submission.json'), JSON.stringify({ id: manifest.id, reports: [report] }, null, 2));
    return { report, errors: errorsByCase, failures, submission: relative('submission.json') };
  } finally {
    if (browser) await browser.close();
    await new Promise(resolve => server.close(resolve));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const { values } = parseArgs({ options: { root: { type: 'string' }, manifest: { type: 'string' }, output: { type: 'string' }, check: { type: 'string', default: 'browser_interaction' }, playwright: { type: 'string' }, channel: { type: 'string', default: 'chromium' } } });
    const result = await runBrowserVerification({ root: values.root, manifestPath: values.manifest, outputDir: values.output, check: values.check, playwrightModule: values.playwright, channel: values.channel });
    console.log(JSON.stringify(result, null, 2));
    process.exitCode = result.report.status === 'passed' ? 0 : 1;
  } catch (error) { console.error(error.message); process.exitCode = 2; }
}
