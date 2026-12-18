// 同一份快照用于列表和任务页。任务记录已结束时，当前证据仍可能需要复核。
export function needsRecheck(task) {
  return task.status === 'completed' && (!task.stale || task.stale.length > 0 || task.issues.length > 0);
}
export function projectStatus({ tasks, warnings, artifacts }) {
  const current = tasks.filter((t) => t.status !== 'cancelled');
  if (current.some((t) => t.status === 'waiting_input')) return 'waiting';
  if (current.some((t) => ['failed', 'waiting_capability'].includes(t.status))) return 'blocked';
  if (current.some((t) => t.status === 'running')) return 'running';
  if (
    warnings.length ||
    current.some((t) => t.status !== 'completed' || needsRecheck(t)) ||
    artifacts.some((a) => ['pending', 'unreadable'].includes(a.progress.state))
  )
    return 'review';
  if (!current.length) return tasks.length ? 'cancelled' : 'idle';
  const verified = new Set(artifacts.filter((a) => a.progress.state === 'verified').map((a) => a.id));
  return current.some((t) => t.contract.artifacts.some((id) => !verified.has(id))) ? 'review' : 'completed';
}
