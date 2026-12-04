# FixGibberish

[![Build](https://github.com/ronresnik/FixGibberish/actions/workflows/build.yml/badge.svg)](https://github.com/ronresnik/FixGibberish/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/ronresnik/FixGibberish)](https://github.com/ronresnik/FixGibberish/releases/latest)

Tired of typing a whole sentence and then realizing the keyboard was in the
wrong language? FixGibberish is a tiny menu-bar (macOS) / tray (Windows) app
that fixes it with one shortcut, so you don't have to retype or paste the
gibberish into a translator.

**Languages:** Hebrew ⇄ English is on by default. Russian ⇄ English and
Russian ⇄ Hebrew can be switched on in the **Languages** menu.

⭐ **If FixGibberish saves you some retyping, please
[star the repo](https://github.com/ronresnik/FixGibberish)**. It helps other
people find it.

| You meant | You typed | FixGibberish gives you |
|---|---|---|
| English, but the Hebrew keyboard was on | `שצ מם' 'רןאןמ ע ןמ יקנרק` | `I am now writing in hebrew` |
| Hebrew, but the English keyboard was on | `tbh fu,c gfahu ctbdkh,` | `אני כותב עכשיו באנגלית` |
| Russian, but the English keyboard was on | `ghbdtn? rfr ltkf` | `привет, как дела` |
| English, but the Russian keyboard was on | `руддщ цщкдв` | `hello world` |

* **Shortcut:** press **⌃⇧Space** (Windows: **Ctrl+Shift+Space**). This fixes
  what you just typed, or the selected text if you haven't typed anything.
  Press it again right away to undo.
* **Automatic detection:** while you type, FixGibberish notices gibberish that
  makes sense in the other layout and shows a small bubble next to the caret.
  Click the bubble or press the shortcut to replace the text, or press ✕ to dismiss it.
* **Fix automatically when certain** (off by default): replaces the text
  without asking when it's unambiguous, then shows an undo hint.
* **Switch keyboard after fixing:** also changes the system keyboard to the
  layout you meant.
* From the menu: **Fix Selected Text** and **Convert Clipboard Text**, plus
  **Languages** (which layout pairs to use), a choice of shortcut and
  **Launch at Login**. When more than one pair could apply (for example
  English keys with both Hebrew and Russian on), FixGibberish picks the
  language that makes sense.

## Install

**Website:** <https://ronresnik.github.io/FixGibberish/>

| Platform | Download |
|---|---|
| macOS 13+ (Apple Silicon & Intel) | [FixGibberish-macOS.dmg](https://github.com/ronresnik/FixGibberish/releases/latest/download/FixGibberish-macOS.dmg) |
| Windows 10/11 (x64) | [FixGibberish-Windows-Setup.exe](https://github.com/ronresnik/FixGibberish/releases/latest/download/FixGibberish-Windows-Setup.exe) |

All versions and their SHA-256 checksums are on the
[Releases page](https://github.com/ronresnik/FixGibberish/releases).

### macOS

1. Open `FixGibberish-macOS.dmg` and drag **FixGibberish** onto **Applications**.
2. Open FixGibberish from Applications. The builds aren't notarized by Apple
   yet, so the first time macOS says it can't verify the app. Click **Done**,
   open **System Settings → Privacy & Security**, scroll down and click
   **Open Anyway** next to FixGibberish. You only need to do this once.
3. A keyboard icon appears in the menu bar. Allow FixGibberish in
   **System Settings → Privacy & Security** under:
   * **Input Monitoring** so it can notice wrong-layout typing, and
   * **Accessibility** so it can type the corrected text.

   The first line of the menu shows whether both are granted. If a permission
   doesn't seem to take effect, quit and reopen the app.
4. Optional: tick **Launch at Login** in the menu.

To uninstall, quit FixGibberish from its menu and move it to the Trash.
Optionally remove it from the two permission lists, and delete
`~/Library/Application Support/FixGibberish`.

### Windows

1. Run `FixGibberish-Windows-Setup.exe`. It installs for your user only, so no
   admin rights are needed. The installer isn't code-signed yet, so if
   SmartScreen warns you, click **More info → Run anyway**.
2. Choose whether FixGibberish should start when you sign in. The installer
   then starts it, and its icon appears in the tray (check the ^ overflow
   area). No permissions are needed.
3. For automatic keyboard switching, install both the Hebrew and the English
   keyboards in **Settings → Time & language → Language & region**.

To uninstall, go to **Settings → Apps → Installed apps → FixGibberish →
Uninstall**.

## Integrations

Every action can be triggered from outside the app with a URL or the CLI.

| Action | URL | CLI |
|---|---|---|
| Fix last typed text / selection | `fixgibberish://fix` | `fixgibberish send fix` |
| Fix selected text | `fixgibberish://fix-selection` | `fixgibberish send fix-selection` |
| Convert clipboard text | `fixgibberish://convert-clipboard` | `fixgibberish send convert-clipboard` |
| Detection on / off / toggle | `fixgibberish://auto-detect/on` (`off`, `toggle`) | `fixgibberish send auto-detect/toggle` |
| Convert text, print the result | – | `fixgibberish convert [--to he\|en\|ru] [--] TEXT` or via stdin |

On macOS the CLI is `/Applications/FixGibberish.app/Contents/MacOS/fixgibberish`.

* **Raycast:** add `integrations/raycast/` under *Settings → Extensions →
  Script Commands → Add Directories*. It gives you Fix Keyboard Layout, Fix
  Selected Text Layout, Convert Clipboard Layout, Toggle Layout Auto-Detect,
  and Convert Text Layout, which takes the text as an argument and copies the
  result. Give any of them a hotkey or alias in Raycast.
* **Alfred, Keyboard Maestro, BetterTouchTool, Shortcuts, Stream Deck:** open
  one of the URLs above, or run `open -g fixgibberish://fix`.
* **Hammerspoon:** `hs.urlevent.openURL("fixgibberish://fix")`.
* **Windows (PowerToys Run, AutoHotkey, Stream Deck…):**
  `start fixgibberish://fix` or `fixgibberish.exe send fix`.
* **Shell pipelines:** `pbpaste | fixgibberish convert | pbcopy`.

URLs carry no data. They can only trigger one of the fixed actions above on
text you typed or selected yourself, so a web page cannot use them to inject text.

## Privacy & security

* **Fully offline.** FixGibberish is a standalone app with no network code and
  no networking libraries. It sends no analytics and makes no connections.
* **Keystrokes stay in memory.** The typing buffer holds at most 512
  characters. It's cleared when you click, move the caret, use a shortcut or
  switch apps, and it's zeroed when cleared. Nothing you type is logged or
  written to disk. The only files FixGibberish writes are its settings
  (`config.json` in the user config directory) and, on macOS, an empty
  single-instance lock file next to them.
* **Password fields are invisible to it.** macOS Secure Input hides them from
  every app, and Windows (UIPI) hides input to elevated (admin) windows.
* **Listen-only.** The macOS event tap and the Windows hooks never block,
  delay or change your input.
* **Your clipboard is preserved.** When FixGibberish uses the clipboard to paste
  long text or a selection, it restores every format afterwards. The temporary
  text is marked so clipboard managers and Windows clipboard history skip it.
* **Memory safety.** It's written in Rust. All OS calls are wrapped in small
  audited `unsafe` blocks, each with a `SAFETY` comment, and the core logic
  crate contains no `unsafe` beyond the volatile buffer wipe.

## How detection works

`crates/core` is pure Rust with no dependencies. It contains:

1. **Key-position conversion** between US QWERTY, the standard Israeli
   (SI-1452) layout and the Russian ЙЦУКЕН ("PC") layout, including
   punctuation keys. Each character is mapped to the physical key that typed
   it, then to what that key types in the target layout.
2. **Character-bigram language models** for English, Hebrew and Russian,
   trained at startup from embedded word lists.
3. **Dictionary hits.** Hebrew lookups also try stripping the prefix letters
   ו ה ב ל מ ש כ.
4. **A conservative verdict.** The app suggests a fix only when the converted
   text scores clearly better than what you typed. It fixes automatically only
   if no typed word is a real word, at least half of the converted words are,
   and the score margin is large. It skips URLs, e-mail addresses, numbers,
   code-like tokens and short fragments.

## Build

```bash
cargo test --workspace
scripts/bundle-macos.sh                # dist/FixGibberish.app + .dmg (native arch)
UNIVERSAL=1 scripts/bundle-macos.sh    # arm64 + x86_64
```

Local builds are ad-hoc signed, so macOS forgets the app's permissions each
time you rebuild. Remove FixGibberish from both permission lists and add it
again afterwards.

For distribution, also set `CODESIGN_IDENTITY="Developer ID Application: …"`
and `NOTARY_PROFILE=<notarytool profile>`.

On Windows, `scripts/bundle-windows.ps1` builds `dist\windows\fixgibberish.exe`
and the installer (requires Inno Setup 6). CI (`.github/workflows/build.yml`)
runs format, clippy and tests on both OSes, then builds the universal DMG and
the Windows installer.

Layout of the code:

```
crates/core      conversion, detection, typing buffer (no deps, no I/O)
crates/app       menu-bar app + CLI
  src/app.rs       state machine: detect → suggest → fix → switch layout
  src/fixer.rs     backspace + retype / clipboard paste with restore
  src/platform/    macos/ (event tap, CGEvent, NSPasteboard, TIS, NSPanel)
                   windows/ (LL hooks, SendInput, clipboard, HKL, GDI popup)
integrations/    Raycast script commands
packaging/       Info.plist, Inno Setup script
```

## License

FixGibberish is an independent project, written from scratch. It isn't
affiliated with, and contains no code from, other keyboard-layout or
"gibberish fixer" tools and extensions.

FixGibberish is **free for personal use** and for noncommercial
organizations, under the [PolyForm Noncommercial License 1.0.0](LICENSE.md).
**Companies need a commercial license** to use it, or to build it into a
product. See [COMMERCIAL-LICENSE.md](COMMERCIAL-LICENSE.md).

Copyright © 2026 Ron Resnik. Third-party components and their licenses are
listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). Contributions are
welcome under the terms in [CONTRIBUTING.md](CONTRIBUTING.md).
