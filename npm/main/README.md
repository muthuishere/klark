# klark

Klark is a terminal multiplexer for coding agents. This package installs the native
`klark` binary for your platform (macOS and Linux, arm64 and x64; Windows x64, which also runs on Windows on ARM).

```sh
npm i -g klark      # or: npx klark
klark --version
```

On Windows the npm launcher always runs through Node, so each call pays Node's startup; the native
installer (`install.cmd`) runs `klark.exe` directly. Update with `npm i -g klark@latest`. `klark update` is disabled for npm installs.

The binary comes from an optional dependency (`@muthuishere/klark-<os>-<cpu>`); do not
install with `--no-optional`. Without npm, use
`curl -fsSL https://raw.githubusercontent.com/muthuishere/klark/master/install.sh | sh`.

Source and docs: https://github.com/muthuishere/klark
