#!/usr/bin/env node
// 宿主事件适配。业务状态只通过 PM Studio CLI 读取，Hook 不写任务完成状态。
import fs from 'node:fs';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { parseArgs } from 'node:util';

const { values } = parseArgs({ options: { root: { type: 'string' }, binary: { type: 'string' }, host: { type: 'string' }, task: { type: 'string' } } });
const deadline = Date.now() + 20000;
let stopState;
const invocationId = `hook-${randomUUID()}`;
let sessionId = null, observedEvent = 'InvalidInput', baselineSaved = false;
const runId = process.env.PM_STUDIO_RUN_ID || null;
let checkedTaskIds = [];

/** 元数据经 Rust 唯一入口保存；记录失败不改变业务检查结论。 */
function observe(outcome, decision = 'none', issueCount = 0, errorCode = null) {
  const result = spawnSync(values.binary, ['--root', values.root, 'observe-hook', '--input', '-'], {
    cwd: values.root, encoding: 'utf8', timeout: 1500, maxBuffer: 64 * 1024,
    input: JSON.stringify({ invocation_id: invocationId, host: values.host, session_id: sessionId,
      task_id: values.task ?? null, run_id: values.task ? runId : null, event: observedEvent, outcome, decision, issue_count: issueCount,
      checked_task_ids: checkedTaskIds,
      error_code: errorCode, baseline_saved: baselineSaved, duration_ms: Math.max(0, Date.now() - deadline + 20000) }),
  });
  if (result.error || result.status !== 0) console.error('PM_STUDIO_OBSERVATION_FAILED：Hook 观测未保存，请检查 diagnostics 与 stderr');
}

/** 复用领域 API 的错误、输入失效和产物检查，不自行推断通过。 */
function call(tool, input = {}, taskId = null) {
  const remaining = deadline - Date.now();
  if (remaining <= 0) throw new Error('PM Studio Hook 检查超时，请执行显式检查');
  const result = spawnSync(values.binary, ['--root', values.root, 'call', tool, '--input', JSON.stringify(input)], {
    cwd: values.root, encoding: 'utf8', timeout: Math.min(5000, remaining), maxBuffer: 4 * 1024 * 1024,
    env: { ...process.env, PM_STUDIO_PURPOSE: 'hook_check', PM_STUDIO_HOST: values.host, PM_STUDIO_SESSION_ID: sessionId ?? '',
      PM_STUDIO_TASK_ID: taskId ?? '', PM_STUDIO_RUN_ID: taskId && values.task === taskId ? runId ?? '' : '', PM_STUDIO_HOOK_INVOCATION_ID: invocationId },
  });
  if (result.error || result.status !== 0) throw new Error(`${tool} 检查失败：${result.error?.message ?? result.stderr.slice(-1500)}`);
  return JSON.parse(result.stdout);
}

/** 对完成记录核对实际输入及文件；等待、取消和失败保持原状态。 */
function inspect() {
  const tasks = call('task_list').tasks;
  if (!values.task && tasks.length > 128) throw new Error('任务超过 128 项，请通过 --task 显式检查当前任务');
  const result = {};
  for (const summary of tasks) {
    if (values.task && summary.id !== values.task) continue;
    checkedTaskIds.push(summary.id);
    const issues = [];
    if (summary.status === 'running') issues.push(`任务 ${summary.id} 尚未完成（${summary.stage}）；继续推进，或在确有阻塞时用 task_status 保存等待原因`);
    if (summary.status === 'completed') {
      try {
        const resumed = call('task_resume', { id: summary.id }, summary.id);
        issues.push(...resumed.completion_issues);
        if (resumed.invalidated_inputs.length) issues.push(`任务 ${summary.id} 的输入已失效：${resumed.invalidated_inputs.join(', ')}`);
        for (const id of resumed.task.contract.artifacts) {
          try {
            const artifact = call('artifact_status', { id }, summary.id);
            if (!artifact.passed) issues.push(`产物 ${id} 未通过当前检查；过期项：${artifact.stale_inputs.join(', ')}；缺少或失败：${artifact.missing_or_failed_checks.join(', ')}；协议问题：${artifact.verification_issues.join(', ')}`);
          } catch (error) { issues.push(`产物 ${id} 无法完成检查：${error.message}`); }
        }
      } catch (error) { issues.push(`任务 ${summary.id} 无法完成检查：${error.message}`); }
    }
    result[summary.id] = { revision: summary.revision, status: summary.status, issues };
  }
  if (values.task && !Object.hasOwn(result, values.task)) throw new Error(`任务不存在：${values.task}`);
  return result;
}

/** 原子保存每个宿主会话的回合起点及重试计数。 */
function save(file, value) {
  const temporary = `${file}.${randomUUID()}.tmp`;
  const fd = fs.openSync(temporary, 'wx', 0o600);
  try { fs.writeFileSync(fd, `${JSON.stringify(value)}\n`); fs.fsyncSync(fd); }
  finally { fs.closeSync(fd); }
  try { fs.renameSync(temporary, file); }
  finally { if (fs.existsSync(temporary)) fs.unlinkSync(temporary); }
}

function block(reason) {
  // Buddy 的 continue:false 不设置 blocking，宿主因此不会续跑。
  return ['codebuddy', 'workbuddy'].includes(values.host)
    ? { hookSpecificOutput: { hookEventName: 'Stop', permissionDecision: 'deny', permissionDecisionReason: reason }, reason }
    : { decision: 'block', reason };
}

/** 业务检查失败和运行异常共用上限，防止没有内置上限的宿主无限续跑。 */
function reportStopFailure(reason, errorCode = 'CHECK_FAILED', issueCount = 1) {
  const { file, baseline } = stopState;
  const fingerprint = createHash('sha256').update(reason).digest('hex');
  baseline.failures = baseline.fingerprint === fingerprint ? baseline.failures + 1 : 1;
  baseline.fingerprint = fingerprint; save(file, baseline);
  if (baseline.failures > 3) {
    observe('failed', 'retry_exhausted', issueCount, errorCode);
    console.error(reason);
    console.log(JSON.stringify({ systemMessage: `${reason}。相同问题已拦截 3 次，自动重试结束，任务仍未完成。` }));
  } else { observe('failed', 'block_requested', issueCount, errorCode); console.log(JSON.stringify(block(reason))); }
}

async function main() {
  if (!values.root || !values.binary || !values.host) throw new Error('Hook 需要 --root、--binary 和 --host');
  if (!['codex', 'claude-code', 'codebuddy', 'workbuddy', 'zcode', 'deepseek-harness', 'cli'].includes(values.host)) throw new Error('不支持的 Hook 宿主');
  const root = fs.realpathSync(values.root);
  if (values.task) {
    observedEvent = 'ExplicitCheck'; observe('started');
    const tasks = inspect(), issues = Object.values(tasks).flatMap(task => task.issues);
    observe(!issues.length && tasks[values.task].status === 'completed' ? 'success' : 'failed', 'none', issues.length, issues.length ? 'CHECK_FAILED' : null);
    console.log(JSON.stringify({ passed: !issues.length && tasks[values.task].status === 'completed', tasks, issues }));
    if (issues.length || tasks[values.task].status !== 'completed') process.exitCode = 2;
    return;
  }
  let raw = '';
  for await (const chunk of process.stdin) {
    raw += chunk;
    if (raw.length > 1024 * 1024) throw new Error('Hook 输入超过 1 MiB');
  }
  const input = JSON.parse(raw);
  if (!['UserPromptSubmit', 'Stop'].includes(input.hook_event_name)) throw new Error('不支持的 Hook 事件');
  if (typeof input.session_id !== 'string' || !input.session_id || typeof input.cwd !== 'string') throw new Error('Hook 缺少 session_id 或 cwd');
  sessionId = input.session_id; observedEvent = input.hook_event_name; observe('started');
  const cwd = fs.realpathSync(input.cwd);
  if (cwd !== root && !cwd.startsWith(`${root}${path.sep}`)) { observe('skipped', 'none', 0, 'OUTSIDE_PROJECT'); console.log('{}'); return; }
  if (!fs.existsSync(path.join(root, '.pm-studio/project.json'))) { observe('skipped', 'none', 0, 'PROJECT_NOT_INITIALIZED'); console.log('{}'); return; }
  let directory = root;
  for (const part of ['.pm-studio', 'runtime', 'hook-state']) {
    directory = path.join(directory, part);
    if (fs.existsSync(directory) && fs.lstatSync(directory).isSymbolicLink()) throw new Error('Hook 状态目录不能是符号链接');
    fs.mkdirSync(directory, { recursive: true });
  }
  const key = createHash('sha256').update(`${values.host}\0${input.session_id}`).digest('hex');
  const file = path.join(directory, `${key}.json`);
  if (fs.existsSync(file) && fs.lstatSync(file).isSymbolicLink()) throw new Error('Hook 会话文件不能是符号链接');
  if (input.hook_event_name === 'UserPromptSubmit') {
    // 仅清理本工具拥有的过期会话快照；限制增长而不触碰其他文件。
    const snapshots = fs.readdirSync(directory).filter(name => /^[a-f0-9]{64}\.json$/.test(name));
    for (const name of snapshots) {
      const old = path.join(directory, name), stat = fs.lstatSync(old);
      if (stat.isFile() && Date.now() - stat.mtimeMs > 7 * 86400000) fs.unlinkSync(old);
    }
    if (fs.readdirSync(directory).length >= 256 && !fs.existsSync(file)) throw new Error('Hook 会话快照已达到 256 项，请清理过期会话后重试');
    const tasks = inspect();
    save(file, { tasks, failures: 0, fingerprint: '' });
    baselineSaved = true;
    observe('success', 'none', Object.values(tasks).reduce((count, task) => count + task.issues.length, 0));
    console.log(JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: `本项目已接入 PM Studio。用户说“帮我做一个需求”、要求 PRD、产品原型或输入 /PM Studio 时，主动读取 ${path.join(root, '.agents/skills/pm-studio/SKILL.md')}。开始先说明 .pm-studio/setup.json 中的实际接入状态。产品任务完成前必须通过 task_finish；等待用户或工具时用 task_status 保存实际原因。` } }));
    return;
  }
  stopState = { file, baseline: { tasks: null, failures: 0, fingerprint: '' } };
  if (fs.existsSync(file)) stopState.baseline = JSON.parse(fs.readFileSync(file, 'utf8'));
  const baseline = stopState.baseline;
  if (!baseline?.tasks || typeof baseline.tasks !== 'object' || Array.isArray(baseline.tasks) || !Number.isSafeInteger(baseline.failures) || baseline.failures < 0) {
    if (!baseline || typeof baseline !== 'object' || Array.isArray(baseline)) stopState.baseline = { tasks: null, failures: 0, fingerprint: '' };
    throw new Error('缺少有效的本轮 Hook 起点，请重新提交需求，或对当前任务执行显式 --task 检查');
  }
  baselineSaved = true;
  const current = inspect();
  const issues = Object.entries(current).filter(([id, task]) => JSON.stringify(task) !== JSON.stringify(baseline.tasks[id])).flatMap(([, task]) => task.issues);
  if (!issues.length) { observe('success', 'allow'); console.log('{}'); return; }
  const reason = `PM Studio 完成检查未通过：${issues.join('；')}`;
  reportStopFailure(reason, 'CHECK_FAILED', issues.length);
}

main().catch(error => {
  const reason = `PM Studio Hook 无法完成检查：${error.message}`;
  console.error(reason);
  if (values.task) { observe('error', 'none', 1, 'HOOK_CHECK_ERROR'); console.log(JSON.stringify({ passed: false, issues: [reason] })); process.exitCode = 2; }
  else if (stopState) {
    try { reportStopFailure(reason, 'HOOK_CHECK_ERROR'); }
    catch (stateError) {
      console.error(`Hook 重试状态无法保存：${stateError.message}`);
      observe('error', 'none', 1, 'HOOK_STATE_ERROR');
      console.log(JSON.stringify({ systemMessage: `${reason}。无法保存重试状态，请修复 Hook 后重新检查；本次未验证通过。` }));
      process.exitCode = 1;
    }
  } else {
    if (values.root && values.binary && values.host) observe('error', 'none', 1, 'HOOK_INPUT_ERROR');
    // 无法识别会话或保存状态时只能报错，不能要求宿主无界续跑。
    console.log(JSON.stringify({ systemMessage: `${reason}。本次未验证通过，请修复 Hook 后重试。` }));
    process.exitCode = 1;
  }
});
