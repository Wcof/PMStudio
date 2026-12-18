export async function api(method, input = {}) {
  let response;
  try {
    response = await fetch("/api/" + method, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(input),
      keepalive: method === 'release',
      signal: ["list", "open", "summary", "refresh", "workbench"].includes(method)
        ? AbortSignal.timeout(method === "list" ? 8000 : 35000)
        : undefined,
    });
  } catch (e) {
    throw Error(
      e.name === "TimeoutError"
        ? "本地工作台响应超时"
        : "无法连接本地工作台，请确认服务正在运行",
    );
  }
  const value = await response.json().catch(() => null);
  if (!response.ok) throw Error(value?.error || "本地工作空间请求失败");
  if (
    !value ||
    typeof value !== "object" ||
    (method === "list" &&
      (!Array.isArray(value.paths) ||
        value.paths.some(
          (p) =>
            !p ||
            typeof p.path !== "string" ||
            typeof p.name !== "string" ||
            !p.key ||
            !Array.isArray(p.hosts),
        ))) ||
    (["open", "refresh"].includes(method) &&
      (!value.key ||
        ![
          value.tasks,
          value.docs,
          value.records,
          value.designs,
          value.artifacts,
          value.warnings,
        ].every(Array.isArray)))
    ||
    (method === "workbench" &&
      (!value ||
        !["notifications", "todos", "tasks", "metrics", "projects", "plugins"].every((key) =>
          Array.isArray(value[key]),
        )))
  )
    throw Error("本地工作台返回的数据不完整");
  return value;
}
