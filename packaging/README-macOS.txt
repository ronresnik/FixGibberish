FixGibberish for macOS
======================

Typed a whole sentence before noticing the keyboard was on the wrong
language? FixGibberish turns it back into what you meant with one shortcut.

  Hebrew typed on the English keyboard:  akuo   ->  שלום
  English typed on the Hebrew keyboard:  יקךךם  ->  hello
  Russian typed on the English keyboard: ghbdtn ->  привет  (turn on Russian in Languages)


INSTALL
-------
1. Drag FixGibberish onto the Applications folder in this window.

2. Open FixGibberish from Applications.

   The app isn't notarized by Apple yet, so the first time macOS says it
   can't verify that FixGibberish is free of malware. To open it anyway:
     a. Click "Done" in that message.
     b. Open System Settings -> Privacy & Security.
     c. Scroll down and click "Open Anyway" next to FixGibberish,
        then confirm.
   You only need to do this once.

   Alternative, in Terminal:
     xattr -dr com.apple.quarantine /Applications/FixGibberish.app

3. A keyboard icon appears in the menu bar (top right of the screen).
   Allow FixGibberish in System Settings -> Privacy & Security under:
     - Input Monitoring  (so it can notice wrong-layout typing)
     - Accessibility     (so it can type the corrected text)
   The first line of the menu shows whether both are granted. If a
   permission doesn't seem to take effect, quit and reopen the app.

4. Optional: tick "Launch at Login" in the menu.


USING IT
--------
- Press Control+Shift+Space to fix what you just typed, or the selected
  text if you haven't typed anything. Press it again right away to undo.
- While you type, a small bubble appears next to gibberish that makes sense
  in another layout. Click it (or press the shortcut) to fix, or click x.
- Menu -> Languages: choose which pairs to use. Hebrew <-> English is on by
  default; Russian <-> English and Russian <-> Hebrew are optional.
- Menu: Fix Selected Text, Convert Clipboard Text, choose another shortcut,
  fix automatically when certain, switch keyboard after fixing.

Everything runs on your Mac. Nothing you type is sent anywhere.


UNINSTALL
---------
Quit FixGibberish from its menu and move it from Applications to the Trash.
Optionally remove it from Input Monitoring and Accessibility, and delete
~/Library/Application Support/FixGibberish


MORE
----
Website:        https://ronresnik.github.io/FixGibberish/
Source & help:  https://github.com/ronresnik/FixGibberish
Report a bug:   https://github.com/ronresnik/FixGibberish/issues

Free for personal and other noncommercial use; see License.md.
If FixGibberish saved you some retyping, please star it on GitHub.
