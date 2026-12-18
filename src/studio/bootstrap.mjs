// 编译时收集资源，在本次进程独占的目录内运行。无需向任何被打开的项目安装程序。
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
const home = fs.mkdtempSync(path.join(os.tmpdir(), "pm-studio-"));
process.once("exit", () => fs.rmSync(home, { recursive: true, force: true }));
// 网页和核心共用本次启动的版本，避免构建目录被清理或程序升级后读写失效。
const binary = path.join(
  home,
  process.platform === "win32" ? "pm-studio.exe" : "pm-studio",
);
fs.copyFileSync(
  process.argv[1],
  binary,
  fs.constants.COPYFILE_EXCL | fs.constants.COPYFILE_FICLONE,
);
const files = JSON.parse(
  execFileSync(binary, ["studio-assets"], { maxBuffer: 8 * 1024 * 1024 }),
);
fs.mkdirSync(path.join(home, "canvas"));
for (const [name, source] of Object.entries(files)) {
  if (!/^(canvas\/)?[a-z][a-z0-9_-]*\.(json|mjs|html|css|js)$/.test(name))
    throw Error("应用资源名无效");
  fs.writeFileSync(path.join(home, name), source, { flag: "wx" });
}
const { start } = await import(pathToFileURL(path.join(home, "server.mjs")));
await start(binary, process.argv.slice(2));
