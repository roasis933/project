// dist/ を配るだけの確認用サーバー。GitHub Pages と同じくサブパスでも動くか見られるよう BASE を受け取る。
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { gzipSync } from "node:zlib";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../dist/", import.meta.url));
const base = process.env.BASE ?? "/";
const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".webmanifest": "application/manifest+json", ".svg": "image/svg+xml", ".png": "image/png" };
createServer(async (req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = normalize(path.startsWith(base) ? path.slice(base.length) || "index.html" : "?");
  try {
    if (file.startsWith("..")) throw 0;
    const body = gzipSync(await readFile(join(root, file)));
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream", "content-encoding": "gzip", "cache-control": "no-cache" }).end(body);
  } catch {
    res.writeHead(404).end();
  }
}).listen(Number(process.argv[2] ?? 4173), process.argv[3] ?? "localhost");
