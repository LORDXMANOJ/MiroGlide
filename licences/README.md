# Licences of the parts in the installer

MiroGlide itself: Apache License 2.0, see [LICENSE](../LICENSE) and [NOTICE](../NOTICE).

The installer also holds these unchanged programs and libraries, taken from the official scrcpy 4.1 package:

| Part | Licence | Source code |
|---|---|---|
| scrcpy 4.1 | Apache-2.0 (same text as [LICENSE](../LICENSE)) | https://github.com/Genymobile/scrcpy/tree/v4.1 |
| adb, Android platform tools 37.0.0 | Apache-2.0 | https://android.googlesource.com/platform/packages/modules/adb |
| FFmpeg 8.1.2 (`avcodec`, `avformat`, `avutil`, `swresample`) | [LGPL-2.1-or-later](LGPL-2.1.txt) | https://ffmpeg.org/releases/ffmpeg-8.1.2.tar.xz |
| libusb 1.0.30 | [LGPL-2.1-or-later](LGPL-2.1.txt) | https://github.com/libusb/libusb/releases/tag/v1.0.30 |
| SDL 3.4.12 | [zlib](SDL.txt) | https://github.com/libsdl-org/SDL/releases/tag/release-3.4.12 |
| dav1d 1.5.3 (inside FFmpeg) | [BSD-2-Clause](dav1d.txt) | https://code.videolan.org/videolan/dav1d/-/tree/1.5.3 |

How they were built: https://github.com/Genymobile/scrcpy/tree/v4.1/app/deps. FFmpeg and libusb are separate DLL files in
the `bin` folder, so you can replace them with your own builds.

The libraries built into MiroGlide's own program are listed with their licences in `THIRD-PARTY.txt`, which
`scripts/make-installer.mjs` writes when it builds the installer. The phone app uses AndroidX, Jetpack Compose, Kotlin,
OkHttp and ZXing, all under Apache-2.0.
