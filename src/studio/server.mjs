import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { once } from "node:events";
import { spawn } from "node:child_process";
import { request, setup, screenshot, stop, thumbnail, pluginViewRoot } from "./projects.mjs";

const assets = {
  "/": "text/html",
  "/studio.css": "text/css",
  "/offline.mjs": "text/javascript",
  "/status.mjs": "text/javascript",
  "/library.mjs": "text/javascript",
  "/workbench.mjs": "text/javascript",
  "/topnav.mjs": "text/javascript",
  "/prototype.mjs": "text/javascript",
  "/app.mjs": "text/javascript",
  "/view.mjs": "text/javascript",
  "/client.mjs": "text/javascript",
  "/elements.mjs": "text/javascript",
  "/plugin_host.mjs": "text/javascript",
  "/slots.mjs": "text/javascript",
  "/prd_view.mjs": "text/javascript",
  "/discovery_view.mjs": "text/javascript",
  "/verify_view.mjs": "text/javascript",
};
function reply(res, status, data, type = "application/json") {
  const binaryImage = type.startsWith("image/") && type !== "image/svg+xml";
  res.writeHead(status, {
    "Content-Type": binaryImage ? type : type + "; charset=utf-8",
  });
  res.end(type === "application/json" ? JSON.stringify(data) : data);
}
export async function start(binary, args) {
  // 首页和项目所需的小型静态资源随进程保留，读取项目时无需访问它们。
  const pages = new Map(
    Object.keys(assets).map((route) => {
      const file = route === "/" ? "index.html" : route.slice(1);
      return [route, fs.readFileSync(new URL(file, import.meta.url))];
    }),
  );
  let origin;
  const httpd = http.createServer(async (req, res) => {
    res.setHeader(
      "Content-Security-Policy",
      "default-src 'self'; frame-src http://127.0.0.1:*; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
    );
    res.setHeader("Cross-Origin-Resource-Policy", "same-origin");
    res.setHeader("X-Content-Type-Options", "nosniff");
    res.setHeader("Referrer-Policy", "no-referrer");
    res.setHeader("Cache-Control", "no-store");
    if ("http://" + req.headers.host !== origin) return reply(res, 403, {});
    const route = new URL(req.url, origin).pathname;
    try {
      if (req.method === "GET" && pages.has(route))
        return reply(res, 200, pages.get(route), assets[route]);
      if (route === "/favicon.ico") return res.writeHead(204).end();
      const pluginView = route.match(/^\/plugin-view\/([a-z0-9-]+)\/(.+)$/);
      if (req.method === "GET" && pluginView) {
        const pluginId = pluginView[1];
        const root = await pluginViewRoot(pluginId);
        if (!root) return reply(res, 404, { error: "插件视图不可用" });
        let parts;
        try {
          parts = pluginView[2].split("/").map(decodeURIComponent);
        } catch {
          return reply(res, 404, { error: "插件视图路径无效" });
        }
        if (
          parts.some(
            (part) =>
              !part ||
              part === "." ||
              part === ".." ||
              part.includes("\\") ||
              part.includes("\0"),
          )
        )
          return reply(res, 404, { error: "插件视图路径无效" });
        let target = root;
        let stat;
        for (let index = 0; index < parts.length; index++) {
          target = path.join(target, parts[index]);
          try {
            stat = fs.lstatSync(target);
          } catch {
            return reply(res, 404, { error: "插件视图不存在" });
          }
          if (stat.isSymbolicLink()) return reply(res, 404, { error: "插件视图路径无效" });
          if (index < parts.length - 1 && !stat.isDirectory())
            return reply(res, 404, { error: "插件视图不存在" });
        }
        if (!stat?.isFile()) return reply(res, 404, { error: "插件视图不存在" });
        const real = fs.realpathSync(target);
        if (real !== root && !real.startsWith(root + path.sep))
          return reply(res, 404, { error: "插件视图路径无效" });
        const types = {
          ".html": "text/html",
          ".css": "text/css",
          ".js": "text/javascript",
          ".mjs": "text/javascript",
          ".json": "application/json",
          ".svg": "image/svg+xml",
          ".png": "image/png",
          ".jpg": "image/jpeg",
          ".jpeg": "image/jpeg",
          ".webp": "image/webp",
        };
        const type = types[path.extname(real).toLowerCase()];
        if (!type) return reply(res, 404, { error: "插件视图类型不受支持" });
        const base = origin + "/plugin-view/" + pluginId + "/";
        res.setHeader(
          "Content-Security-Policy",
          "sandbox allow-scripts allow-forms; default-src 'none'; " +
            "script-src " + base + " 'unsafe-inline'; " +
            "style-src " + base + " 'unsafe-inline'; " +
            "img-src " + base + " data: blob:; " +
            "font-src " + base + " data:; " +
            "connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors " + origin,
        );
        return reply(res, 200, fs.readFileSync(real), type);
      }
      const cover = route.match(/^\/cover\/([a-f0-9]{24})$/);
      if (
        req.method === "GET" &&
        cover &&
        req.headers["sec-fetch-site"] === "same-origin"
      ) {
        const bytes = await thumbnail(cover[1]);
        if (!bytes) return res.writeHead(204).end();
        return reply(res, 200, bytes, "image/png");
      }
      const shot = route.match(/^\/shot\/([a-f0-9]{24})\/([a-f0-9]{64})$/);
      if (
        req.method === "GET" &&
        shot &&
        req.headers["sec-fetch-site"] === "same-origin"
      )
        return reply(res, 200, screenshot(shot[1], shot[2]), "image/png");
      if (
        req.method !== "POST" ||
        req.headers.origin !== origin ||
        req.headers["content-type"] !== "application/json" ||
        !route.startsWith("/api/")
      )
        return reply(res, 403, {});
      let size = 0;
      const chunks = [];
      const bodyLimit = route === "/api/doc_edit" ? 512 * 1024 : 65536;
      for await (const chunk of req) {
        size += chunk.length;
        if (size > bodyLimit) return reply(res, 413, { error: "请缩短输入后重试" });
        chunks.push(chunk);
      }
      const input = JSON.parse(Buffer.concat(chunks).toString());
      return reply(res, 200, await request(route.slice(5), input, roots));
    } catch (e) {
      const message =
        e instanceof SyntaxError
          ? "无法读取数据，请核对文件格式"
          : e.code
            ? "无法访问目录，请检查路径和读写权限"
            : e.message;
      if (!res.headersSent) reply(res, 400, { error: message });
      else res.destroy();
    }
  });
  httpd.maxConnections = 48;
  httpd.requestTimeout = 10000;
  const port = Number(process.env.PM_STUDIO_PORT || 0);
  if (!Number.isInteger(port) || port < 0 || port > 65535)
    throw Error("PM_STUDIO_PORT 必须是有效端口");
  httpd.listen(port, "127.0.0.1");
  await once(httpd, "listening");
  origin = "http://127.0.0.1:" + httpd.address().port;
  const roots = setup(binary, args.filter((s) => s !== "--no-open"), origin);
  const url = origin + "/";
  console.log(JSON.stringify({ studio: url }));
  if (!args.includes("--no-open")) {
    const child = spawn(
      process.platform === "darwin"
        ? "open"
        : process.platform === "win32"
          ? "explorer.exe"
          : "xdg-open",
      [url],
      { stdio: "ignore" },
    );
    child.on("error", () => console.error("请在浏览器打开 " + url));
    child.unref();
  }
  function shutdown() {
    httpd.close();
    httpd.closeAllConnections();
    stop();
  }
  process.once("SIGINT", shutdown);
  process.once("SIGTERM", shutdown);
}
