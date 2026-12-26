# MiroGlide's phone app

Kotlin and Jetpack Compose, Android 8 (API 26) or newer. The PC app installs and updates it over adb.

| Folder in `app/src/main/java/com/mirrorforge/companion` | What it does |
|---|---|
| `notify/`, `service/` | Sends notifications, music, volumes and calls to the PC, and answers from it |
| `desk/` | Hosts the phone's widgets for the PC's desktop, reads the wallpaper |
| `games/` | The controller screen and the key map editor |
| `glide/` | Draws the mouse cursor over other apps |
| `network/`, `telemetry/`, `ui/` | Pages of the first version. Mostly unused, to be cleaned up |

The PC reaches the app only through adb, on a local socket that refuses other phone apps and asks for a one-time key.

Build (JDK 17 and the Android SDK): `gradlew.bat assembleDebug lintDebug testDebugUnitTest`

Raise `versionCode` here and `COMPANION_VERSION` in `src-tauri/src/glide/setup.rs` together.
