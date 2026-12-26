# Progress report

As of 25 December 2026, version 0.1.0 (phone app 1.5.0).

MiroGlide connects an Android phone with a Windows PC. The goal: the phone charges in the next room, and everything on
it can be used from the PC. The core of this works on the test phone.
There is a setup file for Windows. It was tested on a clean Windows without a phone, not yet on another PC with a phone.

**Test setup:** one phone with Android 17 and one PC (Windows 11), mostly over USB.

## What is done

| Part | Tested on the real phone | Not tested yet |
|---|---|---|
| Notifications on the PC | Arrive with app name and icon | Replying from the PC, opening the exact chat |
| Phone apps in windows | Opening, also with the phone locked; resizing, maximising | 30 minutes of use over Wi-Fi |
| Desktop | Icons, pinned apps, taskbar, live previews | Second monitor |
| Home screen copy | 3 pages, wallpaper | Other phone makers |
| Widgets | Music, clock and calendar widgets show live; play and pause from the PC (with an earlier build) | Widgets that open an app, scrolling lists |
| Sound | Music control, volume per kind of sound and per app | |
| Calls | | Answering and declining from the PC |
| Phone games | Button presses from the keyboard and from the phone controller, tried in a calculator app | A real game, sticks, looking around with the mouse |
| PC games | Phone as Xbox controller in one game | Other games, vibration |
| Wi-Fi | Reconnects after the cable is unplugged | Wi-Fi off and on, phone restart |

Glide, shared clipboard, files, photos, screenshots and screen recording are also in the app. They come from an earlier
stage and were not tested again for this report.

## Automatic checks

| Check | Result |
|---|---|
| PC program (Rust) | 170 tests pass, 2 are skipped because they need real hardware |
| Glide engine (Rust) | 61 tests pass |
| Key map editor (TypeScript) | 11 tests pass |
| Phone app (Kotlin) | Unit tests and Android's own code check pass |

## Limits that will stay

- The voice of a phone call stays on the phone. The PC only shows the call.
- Some phone makers' own apps, and Instagram, only work well in the phone's shape, so their windows keep it.
- Some phones don't let the PC allow notifications for the phone app. The offer to use the phone as a controller then
  shows as a small card.

## Next

1. Clean up the phone app: new name, remove the old pages.
2. Tests with more phones, and the open tests above.
3. Real controller support for phone games that have it (no button setup needed).
4. Deck: the phone as a panel of buttons for the PC.
