// Makes a signed Kiln release: the installer and latest.json. It uploads nothing.
//   node dev/release.mjs "First change" "Second change"
// Raise "version" in src-tauri/tauri.conf.json and Cargo.toml first.
import { spawnSync } from "node:child_process"; import fs from "node:fs"; import os from "node:os"; import path from "node:path"; import { fileURLToPath } from "node:url";
const notes = process.argv.slice(2), root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."), core = path.join(root, "src-tauri");
const { repo } = JSON.parse(fs.readFileSync(path.join(core, "updates.json"), "utf8")), secret = process.env.KILN_KEY_PASSWORD || "";
if (!repo || !notes.length) { console.error('Say what changed, like: node dev/release.mjs "Faster backups"'); process.exit(1); }
const tauri = (...a) => { const r = spawnSync("npx", ["--yes", "@tauri-apps/cli@2", ...a.map((x) => `"${x}"`)], { cwd: core, stdio: "inherit", shell: true }); if (r.status) process.exit(r.status); };
const plain = (f) => Buffer.from(fs.readFileSync(f, "utf8"), "base64").toString();
// Whoever has this key can publish updates that every Kiln trusts. Lose it and no installed Kiln can update again.
const key = path.join(os.homedir(), ".kiln-signing", "kiln.key");
if (!fs.existsSync(key)) { fs.mkdirSync(path.dirname(key), { recursive: true }); tauri("signer", "generate", "--ci", "-p", secret, "-w", key); console.log("\nBack up " + key + " somewhere safe. Never share it.\n"); }
fs.writeFileSync(path.join(core, "updates.json"), JSON.stringify({ repo, publicKey: plain(key + ".pub").trim() }, null, 2) + "\n");
// Google sign-in, if set up. These two values identify the app and are part of every copy, but they stay out of the code on GitHub.
const g = path.join(os.homedir(), ".kiln-signing", "google.json");
if (fs.existsSync(g)) { const { clientId, clientSecret } = JSON.parse(fs.readFileSync(g, "utf8")); process.env.KILN_GOOGLE_ID = clientId; process.env.KILN_GOOGLE_SECRET = clientSecret; } else console.log("Building without Google sign-in: " + g + " is not there.");
tauri("build");
const { version } = JSON.parse(fs.readFileSync(path.join(core, "tauri.conf.json"), "utf8")), name = `Kiln_${version}_x64-setup.exe`;
const out = path.join(root, "release", "v" + version), made = path.join(process.env.CARGO_TARGET_DIR || path.join(core, "target"), "release", "bundle", "nsis", name);
fs.mkdirSync(out, { recursive: true }); fs.copyFileSync(made, path.join(out, name));
tauri("signer", "sign", "-f", key, "-p", secret, path.join(out, name));
fs.writeFileSync(path.join(out, "latest.json"), JSON.stringify({ version, notes: notes.join("\n"), date: new Date().toISOString(), file: name, signature: plain(path.join(out, name + ".sig")).trim() }, null, 2));
console.log(`\nReady in ${out}\nOn github.com/${repo}, make a release with the tag v${version} and attach ${name} and latest.json.`);
