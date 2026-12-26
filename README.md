# MiroGlide

**Your Android phone, part of your Windows PC. A free, open alternative to Microsoft Phone Link and Samsung DeX.**

Phone apps in their own windows, a full desktop for your phone, notifications on your PC, your mouse and keyboard on the
phone, and your phone as a game controller. No account, no cloud.

### [Download version 1](https://github.com/LORDXMANOJ/MiroGlide/releases/latest)

| | File | Direct link |
|---|---|---|
| **PC** (Windows 11) | The setup file, `.exe` | [MiroGlide-Setup-0.1.0.exe](https://github.com/LORDXMANOJ/MiroGlide/releases/download/v0.1.0/MiroGlide-Setup-0.1.0.exe) |
| **Android phone** | The companion app, `.apk` | [MiroGlide-Companion-1.5.0.apk](https://github.com/LORDXMANOJ/MiroGlide/releases/download/v0.1.0/MiroGlide-Companion-1.5.0.apk) |

> **Early version.** So far it is tested on one Android 17 phone with Windows 11. Other phones are untested.
> Please [tell us](https://github.com/LORDXMANOJ/MiroGlide/issues) how it works on yours.

![Demo: apps open in windows, line up side by side, and show a preview when minimised](docs/pictures/demo.webp)

*A demo with example content: the desktop is MiroGlide's own, the app windows are drawn.*

**MiroGlide has two parts, and you need both:** the program on your PC, and the **companion app on your Android phone**.
The companion app sends notifications, app icons, widgets and sound controls to the PC, shows the mouse on the phone, and
turns the phone into a game controller.

## Install

1. **PC:** download the setup file and open it. Windows may say *Windows protected your PC*, because MiroGlide has no
   paid certificate. Click *More info*, then *Run anyway*.
2. **Phone:** switch on USB debugging. Settings → About phone → tap *Build number* 7 times, then Developer options →
   *USB debugging*.
3. Connect the phone with a USB cable, start MiroGlide and tap **Allow** on the phone.
4. **Companion app:** MiroGlide puts it on your phone by itself. If that doesn't work, download the `.apk` file above and
   drop it on the *Apps* page of MiroGlide.
5. The phone asks for *notification access* and *Display over other apps* for the companion app. In this version it is
   still called **MirrorForge Companion** there. Turn both on, otherwise notifications and the mouse on the phone don't work.

After that you can also use it over Wi-Fi.

For the phone as a controller in PC games you also need the free
[ViGEmBus driver](https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0). It works, but its makers no longer update it.

## Versions

**Version 1** (0.1.0) is the current one. **Version 2** is next: a tidier phone app.
Everything new is listed in [CHANGELOG.md](CHANGELOG.md).

## What it does

- **Phone apps in PC windows.** Each app gets its own window that you can move, resize and maximise.
- **A desktop for your phone.** A full-screen desktop with your phone's wallpaper, icons, real widgets and a
  taskbar with live previews.
- **Notifications.** Phone notifications show up as Windows notifications and in MiroGlide.
- **Glide.** Push your mouse over the edge of the PC screen and it moves onto the phone. Your keyboard works there too.
- **Sound.** Music control, and a volume slider for each kind of sound and each app.
- **Games.** Play phone games with keyboard and mouse, or use the phone as an Xbox controller for PC games.
- **More.** Shared clipboard, files and photos, screenshots, screen recording, and Wi-Fi that reconnects by itself.

![MiroGlide's home page (demo data)](docs/pictures/home.png)

![The desktop with phone apps and widgets (demo data)](docs/pictures/desktop.png)

**Widgets:** right-click the desktop and choose *Add a widget* to pick from the widgets of the apps on your phone.

![Choosing a widget (demo data)](docs/pictures/widgets.png)

**Apps:** click one and it opens in its own window.

![The apps page (demo data)](docs/pictures/apps.png)

[docs/PROGRESS.md](docs/PROGRESS.md) says exactly what was tested and what wasn't.

## What you need

- Windows 11, or Windows 10 (untested).
- An Android phone with Android 8 or newer. Volume per app, widgets and some other parts need a recent Android.
- A USB cable for the first time.

## Privacy and safety

- Everything runs between your phone and your PC. No account, no server, no tracking.
- The phone app talks to the PC through adb, with a one-time key. Notification texts are never written to disk or logs.
- **USB debugging gives a PC a lot of power over your phone.** Allow only PCs you trust, and switch it off when you
  don't use MiroGlide. With *Wireless* on, the phone accepts adb connections over Wi-Fi from PCs it already trusts, so
  use it only in networks you trust.
- **Games:** some online games ban players for key mapping or virtual controllers. Players report this for PUBG Mobile
  and BGMI. MiroGlide warns you first and hides nothing from games. Use it with offline games.

## Known problems

- The phone app still has the old name "MirrorForge Companion" and old pages (pairing, vitals, sync). You don't need the pages.
- The voice of a phone call stays on the phone. The PC only shows the call.
- Windows may warn about an unknown program, see *Install*.
- Copying the home screen only works with the home screen app of OnePlus, Oppo and Realme phones. On other phones you arrange the icons yourself.
- Widgets that scroll don't scroll yet.

## Help

Try it on your phone and open an [issue](https://github.com/LORDXMANOJ/MiroGlide/issues) with your phone model, Android
version and what happened. Please leave out private things like notification texts and serial numbers.

Want to change the code? Start with [docs/BUILDING.md](docs/BUILDING.md), [docs/DESIGN.md](docs/DESIGN.md) and
[docs/CONVENTIONS.md](docs/CONVENTIONS.md).

## Licence

[Apache License 2.0](LICENSE). MiroGlide stands on [scrcpy](https://github.com/Genymobile/scrcpy),
[Tauri](https://tauri.app) and other open projects, listed in [NOTICE](NOTICE).

App names and logos in the pictures belong to their owners. MiroGlide isn't connected with them, nor with
Microsoft or Samsung. The widgets in the
pictures are drawn examples; yours come from your phone and look the way their apps made them.
