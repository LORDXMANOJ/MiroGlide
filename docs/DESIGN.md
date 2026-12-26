# MiroGlide App — design (agreed 2026-11-19)

A new Windows app, built from scratch, that makes an Android phone feel like part of the PC.
Replaces the old MirrorForge UI (19 confusing pages). **Every existing feature stays**, but pages
with the same purpose are merged into **7 sections**. User experience comes first: the app does
the work, the user does as little as possible, plain language everywhere.

## Stack (decided)
- Tauri 2 (Rust backend) + React 19 + TypeScript + Vite, in this folder.
- `glide-core/` (Rust crate in this folder) is the Glide engine: edge control, clipboard sync,
  safety, cursor overlay. Use it as a path dependency; don't rewrite it.
- Glass UI: the `glisse` npm package (MIT, "Liquid Glass for the web") for buttons, switches,
  sliders, segmented controls, tab bars, menus and glass surfaces, plus our own CSS tokens.
- Some backend logic comes from the first prototype.
- External tools: adb + scrcpy **4.1** in `bin/` next to the app (not committed;
  `scripts/get-tools.ps1` downloads them). Phone companion app: `android-companion/` (package `com.mirrorforge.companion`).

## Look
- Quiet graphite (changed 2026-12-25; the first version was colourful glass).
  The page is a sheet on a darker desk; cards are flat with a hairline; only things that float
  (menus, pop-ups, notifications panel, search) are frosted glass.
- One accent colour, for what is on, selected or new. Green, amber and red only mean a state:
  connected, needs the user, error. No decorative colour or gradients.
- One focal point per page. On Home it is the desk map: this PC with the phone docked at its Glide edge.
- Fonts: system UI ("Segoe UI Variable" on Windows). Few sizes, generous spacing.
- Light motion: 150–260 ms ease-out; none for keyboard actions (search opens at once); respect reduced motion.

## Shell
- Custom title bar (drag region; needs `core:window:allow-start-dragging`), minimise/maximise/close.
- **Search (Ctrl+K)**: pages, actions and phone apps by typing. Ctrl+1…7 open the sections, Ctrl+I the notifications, Ctrl+M the sound.
- Left sidebar with 7 sections (icons + labels): **Home, Apps, Control, Files & Media, Connect,
  Tools, Settings**. Tools is visually de-emphasised (developer stuff).
- **Right info bar**: a slim black strip attached flush to the window's right edge, full height,
  icons only (battery, notifications with count badge, storage, signal/connection, sound, now playing).
  On hover it widens (~250 px) to show details: battery % + charging, latest notification,
  storage used/total with a meter, network, music controls. The bell opens the notifications panel, the speaker the sound panel.
- Closing the window keeps the app in the tray (notifications go on); Quit is in the tray menu.
  Starting with Windows opens in the tray only.

## Phone notifications
- Phone: the companion app's `NotificationListenerService` holds the connection, so its screen can be
  closed. `notify/NotificationBridge.kt` describes the protocol: a local socket reached through an adb
  tunnel only; the PC sends a one-time token through a broadcast only adb may send, and the phone
  accepts only adb's own user ids.
- PC: `src-tauri/src/notifications` receives in Rust, so it works with the window hidden, and shows
  Windows toasts (click = open the app in its window, reply box only if the app offers one, dismiss on
  both sides). The list is grouped by app, on Home and beside the info bar.
- Notification text is never logged and never saved by MiroGlide. Windows keeps toasts in its own
  notification centre until they are cleared, the app starts again or the PC restarts.

- **Mute** (bell beside an app's name) and **do not disturb** only stop pop-ups on the PC; the list goes on.
- **Calls** (`notifications/calls.rs`): a ringing toast with Answer / Decline and a card on top of the
  list, for phone calls and app calls. The voice stays on the phone. Buttons use the calling app's own
  actions; if the phone's own calling app has none, its call keys, and only while that call is there.
- **Exact chat** (setting, off): sends the notification's own "open" action to the app's window.

## Sound (`src-tauri/src/sound`)
- What each app plays comes from Android's media sessions (notification access is enough).
- One slider for each kind of sound. Levels come from the companion app; they are set through adb
  (`cmd audio set-volume`), because newer Android versions ignore volume changes from background apps.
  Android 17 also ignores `cmd media_session volume --set`, although it answers "ok". 
- **Volume of each app** (`sound/app_volumes.rs`, `sound/AppVolumes.kt` in the companion app): Android has no
  setting for it, so a helper started over adb turns down that app's players. Remembered on the PC; without the
  PC every app is at full volume.

## Desktop (`src-tauri/src/desk`, `src/desk`)
- Full screen, our own look: wallpaper, icon pages (drag to arrange), a clock, and a bar with 4 pinned apps, the
  open windows, now playing, sound, notifications, phone and clock. Opens from Home, search or Ctrl+D.
- Pull up on the desk or the bar (or just type): all apps with search.
- Two windows. The **desk** owns the app windows, so Windows keeps them in front of it. The **bar** covers the
  screen too, but only its strip is there (`SetWindowRgn`) until it shows a panel over the apps.
- The bar is on top only while the desktop or an app window is used, and hides for a full-screen app.
- The layout is one setting (`desk.layout`, `src/desk/layout.ts`). Every window hears of changed settings.
- **Preview:** the mouse resting on an open app in the bar shows its live picture in a card (`desk/preview.rs`, `src/desk/Preview.tsx`). Windows draws the picture itself; a minimised window shows how it looked last. Click = go to the window, X = close it.
- **Home screen copy:** places come from the launcher's own report over adb, the wallpaper from a small helper started over adb. Both once, on request.
- **Widgets:** the phone app is a widget host (`Widgets.kt`) and sends every change as a picture; clicks go back. No widget is made by hand. Drawn without the graphics chip: that gave empty pictures on a window that is never shown.

## Games (`src-tauri/src/games`, `src/sections/games`, phone: `games/`)
- One map per game (buttons, sticks, look area) for both keyboard + mouse and the phone controller. Positions are parts of the picture, so they fit every window size.
- Touches go through an extra control-only scrcpy session on the game's own display. Keys from other programs don't count.
- F8 pauses the keys. Alt+Tab, Alt+F4 and the like always reach Windows. Losing focus or the connection lifts all fingers.
- The phone offers the controller when a game opens: a notification, or a small card if notifications aren't allowed for our app.
- First use shows the ban warning. Nothing hides the mapping from a game.

## PC games (`src-tauri/src/xpad`)
- The phone becomes an Xbox 360 controller through the ViGEmBus driver. MiroGlide never installs the driver itself, it opens the official page.

## App icons (`src-tauri/src/apps/icons.rs`)
- The companion app sends the icons of all apps that can be opened, once per app version. MiroGlide
  keeps them in its settings folder.

## First run
1. **Welcome** screen: logo, "Your phone, part of your PC.", one line, four feature tags, **Get started**.
2. **Dashboard**. If no phone: a short how-to-connect video (looping, ~40 s, shows enabling USB
   debugging → plug in → tap Allow) beside 3 steps, "Waiting for your phone…". Disappears when a phone connects.
3. When a phone connects: check the companion app; if missing, install it automatically and help
   with the "display over other apps" permission (try `appops set`, else open the settings page
   on the phone and say "Tap Allow on your phone").
4. Pop-up "Glide is on" (Change settings / Got it), then pop-up "Wireless is ready"
   (Skip / Turn on). Shown once; remembered.

## Sections (merged pages)
| Section | Contains (from the old app) |
|---|---|
| **Home** | Dashboard: desk map with the phone (name, connection, battery, free storage), actions (Mirror screen, Open an app, Screenshot), notifications, switches for Glide / Wireless / Clipboard. Old Home + Devices + Companion status + Music now-playing (in info bar). |
| **Apps** | One grid of all phone apps (real names, icons where possible). Click = open as its own PC window (Desktop mode). Right-click / ⋯ = uninstall, force stop, permissions, export APK. Drop an APK anywhere to install. Taskbar of open windows (tile, cascade, close). Old Desktop + Apps manager + Virtual Displays. |
| **Control** | Glide (edges picker any combination, speed, push time, auto-start), Mirror screen (one button, good defaults; advanced encoder settings tucked away), Clipboard sync switch, Game controller. |
| **Files & Media** | Tabs: Files (browse, drag in/out, transfers), Photos (gallery), Captures (screenshots + screen recordings, record button). Storage analyzer/duplicates/sync under a "Tools" menu. |
| **Connect** | Devices list (one entry per phone; USB/Wi-Fi), automatic Wi-Fi (remembered address, on/off, turn off Wi-Fi access), manual pairing/scan for Android 11+ wireless debugging, companion app status/reinstall. |
| **Tools** | Logs (logcat), ADB terminal, Inspector, Automation, Plugins. Developer area. |
| **Settings** | Appearance (accent, reduce motion), startup, Glide defaults, Desktop window defaults, about. |

## Desktop-mode window behaviour (fixes from user testing)
- scrcpy `--no-vd-system-decorations` (no phone status bar in windows).
- **Every app is resizable** (owner's rule, 2026-12-25): `--flex-display` (window resize reflows the app) and
  ~240 dpi so apps use bigger layouts.
- Only the short list `PHONE_SHAPED` (`desktop/mod.rs`) opens with the **phone's own screen size**: apps that
  can't be resized (some phone makers' Camera and Calculator) and Instagram, which keeps one size for all screens and was
  tiny on the phone after a resizable window. The user can choose otherwise for one app (app menu) or all (Settings).
- After a resizable window closes, the app's old process is ended on the phone (`am kill`, then `am stop-app` if nobody uses it; never "force stop"):
  apps like Instagram otherwise keep the small window sizes on the phone.
- Windows open tall; each app's last window size is remembered.
- Opening Desktop windows must not steal the keyboard from Glide on the main screen.

## Rules
- Plain language; no jargon in the main UI. Advanced options collapsed.
- Never copy Android Dex (proprietary). Build our own.
- Accessibility: real buttons, focus-visible, aria labels, keyboard navigation.

## Next: Deck
- The phone as a panel of buttons for the PC: open programs, key combinations, media, volume, MiroGlide actions.
- Our own code (decided 2026-12-25). The idea comes from [PhoneBox](https://github.com/ersinkoc/phonebox) (MIT).
- The phone sends only the id of a button, never a command. No new port: the existing adb link.
