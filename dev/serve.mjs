// Shows the interface in a normal browser with pretend servers. Not part of the app.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, normalize } from "node:path";
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".webp": "image/webp" };
createServer(async (q, a) => {
  const p = normalize(new URL(q.url, "http://x").pathname).replace(/^[\\/]+/, "") || "index.html";
  try {
    if (p.includes("..")) throw 0;
    let b = await readFile(new URL(p === "mock.js" ? "mock.js" : "../ui/" + p.replaceAll("\\", "/"), import.meta.url));
    if (p === "index.html") b = String(b).replace("<head>", '<head><script src="/mock.js"></script>');
    a.writeHead(200, { "content-type": types[extname(p)] || "text/plain", "cache-control": "no-store" }).end(b);
  } catch { a.writeHead(404).end(); }
}).listen(4173, "127.0.0.1");
