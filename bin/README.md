# bin/: tools that MiroGlide starts (not committed)

Run this once in the project folder:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\get-tools.ps1
```

It downloads **scrcpy 4.1** (which includes **adb**) from its official GitHub release, checks the file
against a known SHA-256 value and unpacks it here.

The phone app goes here too, as `companion.apk`. See docs/BUILDING.md.

How the app finds adb (`src-tauri/src/adb/discovery.rs`):
1. `bin/adb.exe` next to the running app,
2. the project's `bin/` folder (going up from the program, so development builds work),
3. `adb.exe` on `PATH`.
