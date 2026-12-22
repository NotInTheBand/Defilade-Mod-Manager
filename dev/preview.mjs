// Serves the window with made-up data: npm run preview, then open the address it prints.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";

const here = (path) => new URL(path, import.meta.url);
const FILES = {
  "/": ["../ui/index.html", "text/html"],
  "/style.css": ["../ui/style.css", "text/css"],
  "/main.js": ["../ui/main.js", "text/javascript"],
  "/developer.js": ["../ui/developer.js", "text/javascript"],
  "/snapshots.js": ["../ui/snapshots.js", "text/javascript"],
  "/clashes.js": ["../ui/clashes.js", "text/javascript"],
  "/fake-backend.js": ["fake-backend.js", "text/javascript"],
};
const { app } = JSON.parse(await readFile(here("../src-tauri/tauri.conf.json")));

createServer(async (req, res) => {
  const file = FILES[new URL(req.url, "http://localhost").pathname];
  if (!file) return res.writeHead(404).end();
  let body = await readFile(here(file[0]), "utf8");
  if (file[1] === "text/html") body = body.replace("<script", '<script src="fake-backend.js"></script>\n  <script');
  res.writeHead(200, { "content-type": `${file[1]}; charset=utf-8`, "content-security-policy": app.security.csp }).end(body);
}).listen(5178, "127.0.0.1", () => console.log("http://127.0.0.1:5178"));
