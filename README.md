# Mikraze

> **Private pre-release.** All rights reserved. Only invited testers may use it. See [LICENSE](LICENSE).

A lean Minecraft launcher in the spirit of Dawn/Feather, without the extras you don't use,
wrapped in one loud theme: **blaze** (animated embers, fire gradients, glow, motion everywhere).
It's built with Tauri (Rust + your system's own WebView2), so the installer is about 5–10 MB, not 150+ MB.

## What it does

- **Profiles.** Each profile has its own Minecraft version, mods, resource packs, settings and worlds.
- **Fabric is set up automatically.** It always uses the latest stable loader for the version you pick.
- **Performance mods on every new profile.** It adds Sodium, Lithium, FerriteCore, ModernFix, ImmediatelyFast,
  Entity Culling, More Culling and ScalableLux, plus **Polydium** when the profile uses Vulkan.
  Each mod is only added if Modrinth has a build for that exact Minecraft version and it doesn't clash with
  another mod. Anything skipped is listed in a popup. **"🔥 Add / update boosts"** (Mods tab) adds them to
  any profile, imported ones included, and picks up mods that got a build since. Profiles without boosts
  show a big "Boost this profile" banner. Before anything is added, Mikraze reads the `fabric.mod.json` of
  every jar in the profile, so it skips (and tells you why) any boost that:
  - is already there, even as a plain jar from an import or under another mod that provides it,
  - crashes with ("breaks") or conflicts with something installed, in either direction,
    with version ranges respected (e.g. only old Iris versions clash with Sodium),
  - Modrinth marks as incompatible with an installed mod (also filled in for imported mods),
  - would overwrite a different file with the same name, or clashes with OptiFine/OptiFabric/VulkanMod/Embeddium.
  The same check runs for everything you install from Browse Modrinth.
- **Vulkan by default.** At startup the launcher checks whether your GPU supports Vulkan 1.2.
  - 1.21.11 to 26.1.x: Vulkan comes from Polydium.
  - 26.2 and newer: Minecraft has Vulkan built in (Polydium still adds optimizations).
  - No Vulkan support: falls back to OpenGL + Sodium automatically.
  - Each profile can be set to Auto, Vulkan or OpenGL (use OpenGL for Iris shaders).
- **Built-in Modrinth browser** for mods, resource packs, **✨ Shaders** and **⚡ Performance**. Shaders: every
  Iris/OptiFine shader pack for the profile's version (about 740 for 1.21.11); installing one also adds the
  Iris mod (and Sodium, unless it's already there), and on a Vulkan profile Mikraze offers to switch it to
  OpenGL, which Iris needs. Shader packs show in the profile's Resource packs tab. Performance: every Fabric performance
  mod on Modrinth (the "optimization" category, about 1,400 for 1.21.11), filtered to your profile's version;
  the boost-set mods are tagged BOOST.
  Required dependencies (like Fabric API) install automatically. You can switch content on/off or remove it.
- **Import from any launcher** (rail → Import). Finds instances from the Modrinth App, Prism Launcher, PolyMC,
  CurseForge, ATLauncher, GDLauncher, and the normal `.minecraft` folder (that one covers the vanilla launcher,
  Lunar, Feather/Dawn and Badlion). "Browse folder…" handles anything else, such as a MultiMC folder or a
  custom path. Choose what to bring over: settings/keybinds/servers, resource packs, shader packs, worlds,
  replays, screenshots, mod configs and mods.
  Mods are looked up on Modrinth by file hash and re-downloaded as the right Fabric build for the new
  version. Unknown jars are only kept when the version and loader match. Your files in the other launcher
  are never changed. Logins are not imported (sign in again inside Mikraze).
- **Replays gallery** (rail → Replays). Shows every Flashback and ReplayMod recording in your Mikraze
  profiles, and optionally in your other launchers too, with its thumbnail, name, length, world/server,
  date and size. You can filter by type or location and search by name. Thumbnails are cached, so
  they're only unpacked once. **Click a replay** to open it in a big preview window, then
  **"Open in Flashback/ReplayMod editor"**: Mikraze picks the right profile (the one the replay is in,
  or one on the same Minecraft version), adds Flashback/ReplayMod if it's missing, starts the game and
  loads the replay straight into the editor. On 1.21.11 this happens through the Mikraze HUD mod. On other
  versions the game starts and you pick the replay in the mod's own list.
- **Mojang's own Java** is downloaded per version, so you don't have to install Java yourself.
- **Low-pause JVM flags** for smoother frame times, plus a RAM slider per profile.
- **Effects: Full / Lite / Off** in Settings. The ember background pauses whenever the launcher is hidden or minimized, so it costs nothing while you play.
- **After launch:** hide the launcher, close it completely (lowest RAM use), or keep it open for the live log.

Not included on purpose: voice chat, friends, cosmetics, Bedrock, ads, accounts on our own servers.

## Build it on Windows

1. Install **Rust**: https://rustup.rs (accept the defaults; it may ask for the Visual Studio C++ Build Tools, so install those too).
2. Install **Node.js LTS**: https://nodejs.org
3. Double-click **`build-windows.bat`**, or run in this folder:
   ```
   npm install
   npm run build
   ```
   The first build takes a few minutes. The installer ends up in
   `target\release\bundle\nsis\Mikraze_0.1.0_x64-setup.exe`.

For development with hot reload of the UI: `npm run dev`.

## Sharing Mikraze + in-app updates (GitHub)

One-time setup (about 15 minutes):
1. Make a free account on **github.com** and install **GitHub Desktop** (desktop.github.com).
2. GitHub Desktop → **File → Add local repository** → pick your Mikraze folder → "create a repository"
   → **Publish repository**. **Untick "Keep this code private"**, because your friend's launcher has
   to be able to download the releases.
3. Double-click **`setup-updates.bat`** and type your repo (like `yourname/mikraze`). It creates your
   signing key on your PC and walks you through two pastes on GitHub pages it opens:
   the secret `TAURI_SIGNING_PRIVATE_KEY` (private key) and the variables `MIKRAZE_UPDATER_PUBKEY`
   and `MIKRAZE_ACTIVATION_PUBKEY` (public keys). It also creates your activation key (see below).
4. Push a version (GitHub Desktop: **Commit → Push**). GitHub builds Mikraze (first time about 15–20 min,
   watch it under **Actions**) and publishes it under **Releases**.
5. Send your friend the Releases link. He downloads `Mikraze_x.y.z_x64-setup.exe` and installs it.
   Windows may say "Windows protected your PC" (the app isn't code-signed): **More info → Run anyway**.

Every update after that: extract the new Mikraze zip over your folder, then **Commit + Push** in GitHub
Desktop. When the version number changed, GitHub builds and releases it, and every installed Mikraze
(yours and your friend's) shows **"Mikraze vX is out → Update now"** at the top. One click downloads,
installs and restarts. Profiles, worlds and settings are kept. Settings → Advanced has "Check for updates".

**Back up `%USERPROFILE%\.mikraze-keys\updater.key` and never share it.** Updates are signed with it, so
installed launchers only accept updates from you; if it's lost they can't update anymore.

## Updating (without GitHub)

Get the new version into place in any of these ways, then run **`update-mikraze.bat`** in your Mikraze folder:
- extract the new zip **over** your Mikraze folder (replace files) and double-click the script, or
- leave the new zip, or its extracted "Mikraze source" folder, in Downloads and double-click the script, or
- drag the zip or extracted folder onto the script.

It copies in the new files, rebuilds (about a minute, because the build cache is kept), closes Mikraze,
installs over it and starts it again.
Your profiles, worlds, replays, accounts and settings live in `%APPDATA%\dev.mikraze.launcher` and are
never touched by updating, reinstalling or uninstalling (unless you tick "delete app data" in the uninstaller).
The current version is shown in Settings → Advanced.

## Online play through Prism (no Azure needed)

1. Install **Prism Launcher** (prismlauncher.org), open it once and add your Microsoft account
   (Accounts → Add Microsoft).
2. That's it. Mikraze finds Prism automatically, and **Play** now starts your profile online through Prism.
   Settings → Online play shows the status and lets you pick the account or Prism's location.

How it works: each Mikraze profile gets a matching Prism instance (in the "Mikraze" group) whose game
folder is a **link** to the Mikraze profile folder. Mods, boosts, Polydium, settings, worlds and replays
are the same files. Mikraze also sets that instance's RAM, JVM flags and Java to match. Prism handles
the login and starts the game. Mikraze only reads the *names* of Prism's accounts, never its login data.

- Change mods and settings in Mikraze, not in Prism (Mikraze rewrites the instance each time you press Play).
- Deleting the instance in Prism, or deleting the profile in Mikraze, only removes the link.
- Profile settings → "Join server on launch" drops you straight into a server (works for direct launches too, 1.20+).
- The game log shows in Prism's window for these launches.

## Microsoft login (needed for online servers)

Offline accounts work right away for singleplayer and offline-mode servers. For real accounts:

1. Go to https://portal.azure.com → **App registrations** → **New registration**.
2. Supported account types: **Personal Microsoft accounts only**.
3. Open the app → **Authentication** → turn on **Allow public client flows** → Save.
4. Copy the **Application (client) ID** into Mikraze → Settings.
5. New Azure apps must also be approved for the Minecraft API. Apply through Mojang's form
   (linked from the Minecraft Wiki page "Microsoft authentication"). Until then, login ends with a
   "403 / not approved" message. Everything else works in the meantime.

## Where things are stored

`%APPDATA%\dev.mikraze.launcher\`

- `instances\<id>\minecraft\`: a profile's game folder (mods, resourcepacks, saves, options.txt)
- `versions`, `libraries`, `assets`, `runtimes`: shared game files, downloaded once
- `accounts.json`: login tokens. Keep this file private.

## Project layout

- `core/`: the launcher engine (Rust): Mojang/Fabric install, Java, Modrinth, profiles, Vulkan check, launching, login.
  `cargo test -p mikraze-core` runs its tests.
- `src-tauri/`: the desktop app; connects the UI to the engine.
- `src/`: the UI (plain HTML/CSS/JS, no framework).

Change the performance mod list in `core/src/perf.rs`.

## Invite-only activation

Release builds open on a lock screen until someone enters an **invite code**. To invite someone:

1. In **your** Mikraze: Settings → **Testers** → **Manage codes** → type their name → **Create code**.
2. Send them the code (like `MKZ-7F3K-QX92-HB4D`). They enter it once on the lock screen.

The list shows every code: who it's for, whether it's been used, which PC has it, when it was last
online, and the version it runs. Per code:

- **Turn off**: their Mikraze locks within about a minute, no restart needed. If it was hidden behind the
  game, the window comes back up on the lock screen. If it's closed, it locks the next time it starts.
  **Turn on** brings it back; they enter the code again.
- **New PC**: frees the code so it can be activated on a different PC (e.g. they got a new computer).
- **🗑 Delete**: removes the code for good.

A code works on the first PC that uses it. Anyone else who tries it gets "already in use on another PC".
Mikraze checks its code when it starts and every minute while it runs. Without internet it keeps working
for 5 days after the last successful check, then asks to go online. The server only saves "last online"
every 10 minutes, which keeps it far inside Cloudflare's free limits; your list shows ● Online now for
anyone seen in the last 12 minutes.

**How it works:** the codes live on a small free Cloudflare Worker (`server/worker.js`) at
`https://mikraze-codes.agentmikra2000.workers.dev`, stored in the KV namespace `mikraze-codes`.
Only your PC can manage codes: its requests are signed with `%USERPROFILE%\.mikraze-keys\activation.key`,
and the server only knows the matching public key. Your own Mikraze also unlocks automatically because
of that key, and the Testers panel only shows there. Local builds (`build-windows.bat`) have no lock.

To change the server code: Cloudflare dashboard → Workers & Pages → **mikraze-codes** → Edit code.
To test it locally: `cd server && npx wrangler dev` with `OWNER_PUBKEY=<hex>` in `server/.dev.vars`.

Limits: this keeps out people who get the installer or someone else's code. It doesn't stop a skilled
programmer from modifying the app, and anyone with the source code could build an unlocked copy,
which is a reason to make the source repo private.

## Mikraze HUD (Right Shift menu)

Every **1.21.11** profile automatically gets the Mikraze HUD mod (bundled inside the launcher, so no
download is needed). In game, press **Right Shift**:

- **HUD:** FPS, CPS, Keystrokes, Armor Status, Potion Effects, Coordinates, Ping, Clock
- **Visual:** Fullbright, Low Fire, No Hurt Cam
- **Gameplay:** Zoom (hold **C**, scroll while zooming to adjust), Toggle Sprint

Click a module to toggle it, and right-click it for its settings. **Edit HUD layout** lets you drag
elements, scroll to resize them and right-click to reset them. Both keys can be rebound in
Options → Controls → Mikraze. Settings are saved in the profile's `config/mikraze.json`.
Removing the mod in the Mods tab keeps it removed ("Re-check boosts" brings it back).

Source: `hud-mod/` (Fabric, Mojang mappings). Build it with `gradlew build` (needs Java 25 for Gradle).
The launcher embeds `hud-mod/dist/mikraze-hud-1.21.11.jar`.

## Next up

- Mikraze HUD for more Minecraft versions (26.x)
- Auto-updates and a "share profile" export

## License

Proprietary, all rights reserved. Invited testers only. See `LICENSE`.
