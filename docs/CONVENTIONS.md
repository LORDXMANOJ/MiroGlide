# MiroGlide conventions

Read `docs/DESIGN.md` first (what we are building). This file is *how* we build it.
Every agent working in this folder follows these rules.

## Folder layout

```
MiroGlide-App/
  package.json, vite.config.ts, tsconfig.json, index.html
  bin/                    adb + scrcpy 4.1 (not committed; see bin/README.md)
  docs/                   DESIGN.md, CONVENTIONS.md, PROGRESS.md, pictures/
  glide-core/             Glide engine crate (path dependency; don't rewrite it)
  android-companion/      phone companion app
  src/                    React frontend
    main.tsx              global CSS imports, theme
    App.tsx               providers + Welcome-or-Shell switch
    app/sections.tsx      the 8 sections (sidebar + router read this list)
    app/router.tsx        state router: useNav() -> { section, params, go }
    shell/                TitleBar, Sidebar, InfoBar, Inbox + NotificationsPanel, SoundPanel,
                          SidePanel (the frame of both), CommandPalette,
                          Shell (keyboard shortcuts), Logo
    components/           shared UI + index.ts + components.css
    lib/                  ipc.ts (all Rust calls), phone.tsx, settings.tsx, format.ts,
                          notifications.ts, sound.ts (music + volumes), appIcons.ts
    desk/                 the full-screen desktop: own page (desk.html), two windows (desk, bar)
    sections/<section>/   one folder per section: home, apps, control, files,
                          connect, tools, settings (+ welcome for first run)
    styles/tokens.css     design tokens;  styles/base.css  reset + base elements
  src-tauri/
    src/lib.rs            module list + command registration list
    src/commands/         thin #[tauri::command] wrappers, one file per feature
    src/<feature>/        the real logic, one folder per feature (adb, phone, settings, system)
    capabilities/default.json, tauri.conf.json, icons/
```

## Add or fill a section page

1. The page lives in `src/sections/<id>/<Name>Page.tsx` and is already registered in
   `src/app/sections.tsx`. Replace the `PlaceholderPage` body with the real page.
2. Start with `<div className="mg-page"><PageHeader title="…" description="…" /> … </div>`.
   Keep exactly one `<h1>` per page (PageHeader renders it).
3. Put section CSS in the same folder (`<id>.css`) and import it from the page. Prefix
   classes with the section name (`.files-grid`), use tokens only.
4. Navigate with `const { go } = useNav(); go("control", { focus: "glide" })`; read
   `params` in the target page.
5. Need phone data? `const { phone, online, status } = usePhone()`. Need a saved
   preference? `const [v, setV] = useSetting("control.glideEdge", "right")` (add the key
   to `SETTING_KEYS` if other code needs it).
6. A new section (rare) = add a folder + one entry in `SECTIONS`.

## Add a Rust command

1. Logic in a feature folder: `src-tauri/src/<feature>/mod.rs` (+ more files).
   Run external tools through `crate::adb::adb(&[...])` / `crate::adb::shell(serial, &[...])`
   or `crate::system::run(path, args, timeout)`: they hide the console window and time out.
2. Wrapper in `src-tauri/src/commands/<feature>.rs`:
   ```rust
   #[tauri::command]
   pub async fn mirror_start(serial: String) -> Result<(), String> { … }
   ```
   Validate inputs again in Rust (serials, paths). Return plain-language `Err` strings.
   Structs crossing IPC use `#[derive(Serialize)] #[serde(rename_all = "camelCase")]`.
3. Register (keep both lists alphabetical, inside the marked blocks):
   - `src-tauri/src/lib.rs` → FEATURE MODULES: `pub mod <feature>;`
   - `src-tauri/src/commands/mod.rs` → COMMAND MODULES: `pub mod <feature>;`
   - `src-tauri/src/lib.rs` → COMMAND REGISTRATION: `commands::<feature>::<command>,`
4. Add a typed wrapper in `src/lib/ipc.ts` (same name in camelCase, same argument names)
   and, if useful in the browser preview, a preview fallback. Components never call
   `invoke` directly.
5. If the frontend calls a new Tauri core/plugin API, add the exact permission to
   `src-tauri/capabilities/default.json` (least privilege).
6. Blocking work (files, big parsing) goes in `tauri::async_runtime::spawn_blocking`.
   Shared state: `app.manage(...)` in `lib.rs` setup, behind a `Mutex`.

## Design tokens and components

- Tokens: `src/styles/tokens.css`. Colours (`--ink`, `--ink-muted`, `--ink-faint`,
  `--accent`, `--green`, `--amber`, `--red` + `-soft`/`-line`), glass (`--glass-bg`,
  `--glass-fill`, `--glass-line`, `--glass-blur`, `--glass-highlight`), shadows
  (`--shadow-sm/md/lg`), radii (`--radius-xs…xl`, `--radius-pill`; nested corners are
  concentric: outer = inner + padding), spacing (`--space-1…12`, 4 px grid),
  type (`--text-xs…3xl`, `--weight-*`), motion (`--dur-fast/base/slow`, `--ease-out`).
  Never hard-code these values in components.
- Components (`import { … } from "../../components"`):
  `GlassPanel`, `Button` (primary = white pill, one per screen; secondary; accent),
  `Switch` (needs `aria-label`), `SwitchRow`, `PageHeader`, `EmptyState`, `PlaceholderPage`,
  `Modal` (dialog or `variant="sheet"`), `Badge`, `CountBadge`, plus glisse's
  `SegmentedControl`, `Slider`, `Menu`, `SearchField`, `Input`.
  Button and Switch are built on the `glisse` package (MIT). Add new shared components to
  `components/index.ts` and style them in `components.css` with the `mg-` prefix.
- Icons: `lucide-react`, 18–20 px, `aria-hidden="true"` when next to text.
- Colour means something: `--accent` = on, selected, new; `-soft`/`-line`/`-ink` variants for tinted
  labels (`--green-ink`, `--amber-ink`, `--red-ink` are the readable text versions).
- App icons: `<AppIcon app={…} size="xs|sm|md" />` (`sections/apps/AppTile.tsx`) shows the real icon, or a letter.
- Starting scrcpy: take a turn first (`crate::scrcpy_gate::turn()`), or two starts break each other.
- Something new to or from the companion app: a message in `notify/NotificationBridge.kt` and in
  `src-tauri/src/phone_link.rs`, handled in the feature's own folder. Raise `versionCode` and
  `COMPANION_VERSION` (`glide/setup.rs`) together.
- New page or action: add it to `useCommands` in `shell/CommandPalette.tsx` so Ctrl+K finds it
  (pages in `SECTIONS` are there already).
- First-run pop-ups: `GlidePopup` / `WirelessPopup` in `sections/home/FirstRunPopups.tsx`
  (UI only). Save `SETTING_KEYS.glidePopupSeen` / `wirelessPopupSeen` when shown.

## Rules

- **Plain language.** "Phone", "Wi-Fi", "Tap Allow on your phone". No jargon in the main UI
  (no "ADB", "transport", "serial", "TCP"); keep those in Tools or collapsed "Advanced" areas.
  Errors say what happened and what to do.
- **The app does the work.** Good defaults, no manual setup steps when the app can do it.
- **Accessibility.** Real `<button>`s for actions, never clickable `<div>`s. Every icon-only
  control has `aria-label`. Visible focus (`:focus-visible` ring from tokens). Don't nest
  interactive elements. Pop-ups use `Modal` (focus trap, Escape). Live status text uses
  `role="status"`. Respect `prefers-reduced-motion` (tokens already zero the durations).
- **Motion.** 150–260 ms, ease-out, transitions on specific properties (never `all`).
  Changing numbers use `.tabular`.
- **Layout.** Must work at 1000×660 (minimum window) and larger. The right info bar is
  52 px wide when closed; content never sits under it.
- **Safety.** The phone is real: never run destructive adb commands without the user asking.
  Long adb calls always have a timeout.
- **Verify** before handing off: `npx tsc --noEmit`, `npx vite build`,
  `cd src-tauri && cargo check` (and `cargo test --lib`). Browser preview:
  `npx vite --port 5181` then open `/?preview=phone`, `/?preview=none`, `&popup=glide`.
  (Port 1420 is used by `tauri dev`; don't start `tauri dev` on someone else's screen.)

## Change the phone app

Raise `versionCode` in `android-companion/app/build.gradle.kts` and `COMPANION_VERSION` in
`src-tauri/src/glide/setup.rs` together (a test checks it); phones with an older one are then updated.
Android only updates an app signed with the same key: a copy built on another PC has to be uninstalled
on the phone first. Build with `gradlew assembleDebug` (JDK 17); release copies go in `bin/companion.apk`.
