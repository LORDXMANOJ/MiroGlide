# Building MiroGlide

You need [Node.js](https://nodejs.org) 20.19 or newer, [Rust](https://rustup.rs), the
[Tauri requirements](https://v2.tauri.app/start/prerequisites/), JDK 17 and the Android SDK.

In PowerShell, in the project folder:

```powershell
# 1. adb and scrcpy (official download, checked)
powershell -ExecutionPolicy Bypass -File scripts\get-tools.ps1

# 2. The phone app
cd android-companion
.\gradlew.bat assembleDebug
copy app\build\outputs\apk\debug\app-debug.apk ..\bin\companion.apk
cd ..

# 3. The PC app
npm ci
npx tauri build --no-bundle
.\src-tauri\target\release\miroglide.exe
```

The setup file for other people, with the tools and the phone app inside:

```powershell
node scripts\make-installer.mjs
```

A phone app you build yourself has your own signature. If the one from the release page is on the phone, uninstall it first.
