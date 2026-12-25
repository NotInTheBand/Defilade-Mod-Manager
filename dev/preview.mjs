// Serves the window with made-up data: npm run preview, then open the address it prints.
import { createServer } from "node:http";
import { readdir, readFile } from "node:fs/promises";

const here = (path) => new URL(path, import.meta.url);
const FILES = {
  "/": ["../ui/index.html", "text/html"],
  "/style.css": ["../ui/style.css", "text/css"],
  "/main.js": ["../ui/main.js", "text/javascript"],
  "/developer.js": ["../ui/developer.js", "text/javascript"],
  "/snapshots.js": ["../ui/snapshots.js", "text/javascript"],
  "/clashes.js": ["../ui/clashes.js", "text/javascript"],
  "/tags.js": ["../ui/tags.js", "text/javascript"],
  "/missing.js": ["../ui/missing.js", "text/javascript"],
  "/scenarios.js": ["../ui/scenarios.js", "text/javascript"],
  "/pages.js": ["../ui/pages.js", "text/javascript"],
  "/sheets.js": ["../ui/sheets.js", "text/javascript"],
  "/sheets.css": ["../ui/sheets.css", "text/css"],
  "/data.js": ["../ui/data.js", "text/javascript"],
  "/splash.html": ["../ui/splash.html", "text/html"],
  "/splash.css": ["../ui/splash.css", "text/css"],
  "/splash.js": ["../ui/splash.js", "text/javascript"],
  // Only in development builds, see src-tauri/src/lobby.
  "/lobby-back.js": ["../src-tauri/src/lobby/back.js", "text/javascript"],
  "/fake-backend.js": ["fake-backend.js", "text/javascript"],
};
for (const name of await readdir(here("../ui/splash"))) FILES[`/splash/${name}`] = [`../ui/splash/${name}`, "image/webp"];
const { app } = JSON.parse(await readFile(here("../src-tauri/tauri.conf.json")));

createServer(async (req, res) => {
  const file = FILES[new URL(req.url, "http://localhost").pathname];
  if (!file) return res.writeHead(404).end();
  let body = await readFile(here(file[0]));
  if (file[1] === "text/html") body = String(body).replace("<script", '<script src="fake-backend.js"></script>\n  <script src="lobby-back.js"></script>\n  <script');
  res.writeHead(200, { "content-type": `${file[1]}; charset=utf-8`, "content-security-policy": app.security.csp }).end(body);
}).listen(5178, "127.0.0.1", () => console.log("http://127.0.0.1:5178"));
