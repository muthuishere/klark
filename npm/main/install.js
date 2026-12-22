// Called by the shim on its first run (macOS, Linux): replace bin/klark (a Node shim) with the native binary so every klark
// call skips Node startup. Best effort and safe to run twice: on any failure the shim stays
// and keeps working.
"use strict";
const fs = require("fs");
const path = require("path");

const PLATFORMS = {
  "darwin arm64": "@muthuishere/klark-darwin-arm64",
  "darwin x64": "@muthuishere/klark-darwin-x64",
  "linux arm64": "@muthuishere/klark-linux-arm64",
  "linux x64": "@muthuishere/klark-linux-x64",
};
// Windows: npm's klark.cmd runs the Node launcher, so there is nothing to swap (and the running
// exe could not be replaced anyway). bin/klark stays the launcher and starts klark.exe.

function isShim(file) {
  const fd = fs.openSync(file, "r");
  try {
    const buf = Buffer.alloc(2);
    fs.readSync(fd, buf, 0, 2, 0);
    return buf.toString() === "#!";
  } finally {
    fs.closeSync(fd);
  }
}

function main() {
  if (process.platform === "win32") return;
  const pkg = PLATFORMS[process.platform + " " + process.arch];
  if (!pkg) return;
  const source = path.join(path.dirname(require.resolve(pkg + "/package.json")), "bin", "klark");
  const target = path.join(__dirname, "bin", "klark");
  if (!fs.existsSync(source) || !fs.existsSync(target)) return;
  if (!isShim(target)) return; // already the native binary
  const temp = target + ".tmp-" + process.pid;
  try {
    try {
      fs.linkSync(source, temp);
    } catch (_) {
      fs.copyFileSync(source, temp);
    }
    fs.chmodSync(temp, 0o755);
    fs.renameSync(temp, target);
  } finally {
    try {
      fs.unlinkSync(temp);
    } catch (_) {}
  }
}

// The package has no install script (npm 11.17+ warns about them and npm 12 blocks them), so this
// is often the path that swaps the native binary in.
function replaceShim() {
  try {
    main();
  } catch (_) {
    // Keep the shim; it still works.
  }
}

module.exports = { replaceShim };

if (require.main === module) {
  replaceShim();
}
