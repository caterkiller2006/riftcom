# Changelog

Numbering: `0.<milestone>.<fix>`. The network **protocol** number is independent: a client and a server only understand each other if it is identical.
When the protocol changes, **update the server before the clients**. The full guide is in `README`.

## 0.37.0 — echo cancellation on speakers (protocol 10, unchanged)

- **Echo cancellation** (Settings, off by default): if you listen on speakers, your microphone no longer sends the voices and sounds played by Riftcom back to the others.
- It does not affect the sound of games or other software. With a headset, leave it off.
- The server does not change.

## 0.36.3 — finishing a Docker server takeover (protocol 10, unchanged)

- **Docker server**: at the end of `riftcom-docker adopt`, the script lets you check, then offers to delete the old container if everything works, or to put it back. The data is never erased.
- Nothing changes in the Windows applications.

## 0.36.2 — Docker Compose installed by the script (protocol 10, unchanged)

- **Docker server**: when Docker Compose is missing, answering "y" now really installs it. The answer was ignored.
- Nothing changes in the Windows applications.

## 0.36.1 — Docker script (protocol 10, unchanged)

- **Docker server**: a single script, `install-docker.sh`, installs, updates, stops, starts and configures the servers. It is then called `riftcom-docker`.
- **Docker Compose** is now required. If it is missing, the script offers to install it on Debian, Ubuntu and Mint.
- **Server already started by hand**: `riftcom-docker adopt <container>` takes it over with its data.
- Nothing changes in the Windows applications.

## 0.36.0 — image framing and displayed role (protocol 10, unchanged)

- **Framing**: an avatar or a server icon can be framed before it is sent, like the banner.
- **Whole image**: an avatar, icon or banner can be shrunk until the whole image is visible. The empty space is filled with a blurred copy of the image.
- **Avatar in Settings**: choose it without being connected.
- **Displayed role**: when several roles have the same priority, the one granting the most permissions is shown, then the first in alphabetical order. It no longer depends on the order in which they were given. **The server must be up to date.**

## 0.35.0 — long soundboard sounds (protocol 10, unchanged)

- **New permission** `long_sounds` (*Long sounds*): roles that have it can send sounds of up to 5 minutes, for example an anthem before a race. Without it, the limit stays at 30 seconds. Roles with every permission already have it.
- **Update the server first**, then the clients that send these sounds. Listeners have nothing to do.

## 0.34.3 — new versions announced sooner (protocol 10, unchanged)

- **New version**: the client and the server application check on every opening (at most once an hour), then once a day while they stay open. Before, the announcement could wait until the next day.

## 0.34.2 — a visible answer to “Check now” (protocol 10, unchanged)

- **Check now** (client and server application): a new version is announced in a window inside the application. Before, the banner appeared at the top, out of sight. The automatic check keeps its discreet banner.

## 0.34.1 — clearer tabs, double-click (protocol 10, unchanged)

- Tabs: a muted microphone or headset now shows on each tab, even when it is not the one displayed.
- Double-click a person to open their private messages.
- Interface in English, Spanish, Italian and German: role permissions, combined shortcuts and channel details are now translated.

## 0.34.0 — Linux server (protocol 10, unchanged)

- **Linux server** for a VPS, a Raspberry Pi or a PC (x86_64 and 64-bit ARM), installed with a single script. It runs as a service, restarts with the machine, and can host several servers.
- **Docker image**, with a ready-to-use example for two servers.
- **`riftcom-server`**: a single data folder (`--data`), settings through environment variables, password in a file, and clean stop.
- The files are the same as on Windows: a server can move from one to the other and keep its fingerprint.
- Nothing changes in the Windows applications. The REST API for Linux will come later.

## 0.33.1 — sortable tabs and servers (protocol 10, unchanged)

- **Tabs**: drag a tab to move it. The “next tab” key follows this new order.
- **Server Hub**: drag a row to change the order of your servers. It is remembered from one launch to the next.
- Nothing changes on the server side.

## 0.33.0 — customization and several servers (protocol 10, unchanged)

- **Customization**: give your server a name, an icon and a banner, in the new *Server* tab of the Admin Node. Everyone sees them immediately, instead of the address.
- **The client remembers** each server's icon and name: the Server Hub shows them even offline. When a server changes its icon, the new one replaces the old one.
- **Number of slots** adjustable from 2 to 512, with reserved slots if you want.
- **New permissions** `edit_server` (customize) and `reserved_slot` (use the reserved slots). Roles with all permissions already have them.
- **Several servers** in the same application, each with its own port, password, channels, roles and bans. Your current server does not change: it becomes the first in the list.
- **Full server**: a privilege key is no longer lost when all slots are taken.
- Update the **server**, then the clients. Older versions can still connect, without seeing the customization.

## 0.32.0 — tabs, several servers at once (protocol 10, unchanged)

- **Tabs**: open more connections with the **+** button, up to eight, to other servers or to the same one. Each tab has its own channel and chat.
- **Automatic microphone**: it only speaks in the active tab and stays silent in the others, which you still hear at an adjustable volume. A click or a key, even in game, switches between them.
- **Indicators** in the other tabs: someone is talking, whispering to you or has written to you.
- **New permission** `double_connection`: connect twice to the same server, in two channels. A small **2** marks the second connection. Roles with every permission already have it.
- After a network cut, each tab takes its place back without leaving a “ghost”.
- Update the **server** first for the double connection. Different servers work right away.

## 0.31.0 — soundboard (protocol 10, unchanged)

- **Soundboard**: a grid of sounds to play with a click or a key, even in game. You choose the number of rows and columns and, for each slot, the name, color, file (30 seconds at most), volume and destination: your channel or a Whisper profile.
- **New permission** `soundboard`: the menu only appears for roles that have it. Roles with every permission already have it.
- **Microphone muted during the sound**, adjustable per slot. *Listen just for me* lets you try without disturbing anyone, and *Stop* stops everything.
- **Sharing**: export your grid with its sounds, or import someone else's. Keys are not shared.
- Update the **server** first: without it, the permission does not exist and the menu stays hidden. Older clients hear the sounds without updating.

## 0.30.0 — welcome message and sounds (protocol 10, unchanged)

- **Welcome message**: write a text in the Admin Node that is shown at every connection, in the chat or in a window. `{pseudo}` becomes the person's nickname.
- **New permission** `edit_welcome` to choose which roles may edit it. Roles with every permission already have it.
- **Sounds** when you enter a channel, when someone joins or leaves it, on disconnection and, if you want, for private messages. Four styles, a separate volume, and your own files if you prefer.
- **No bursts**: fifty people moved at once make a single sound. No sound while deafened.
- Update the **server**, then the clients, to get the welcome message. Older clients still connect, without seeing it.
- **Blank icon fixed**: after uninstalling and reinstalling, the taskbar shows the Riftcom icon again. In that case you need to pin it again; a one-click update keeps the pin.
- **Installer**: over an older version, it now offers to install the new one directly, without uninstalling. Settings and the pin are kept.

## 0.29.1 — volume per person (protocol 10, unchanged)

- **More effective volume per person**: at 200%, the person sounds about twice as loud (+10 dB instead of +6).
- **No more clipping**: a limiter holds back peaks instead of cutting them, even when several people speak loudly at once.
- **Volume remembered** for each person and each server, even after a reconnection, a restart or a nickname change. A person set to 0% is marked in the list.
- Forced announcements: heard at 100% or more, keeping a volume you had raised.

## 0.29.0 — visible whispers and small windows (protocol 10, unchanged)

- **See who is whispering to you**: their avatar is ringed in the color of their role, with a speaker next to their name, or a megaphone for a forced announcement. Only the recipients of a whisper see it.
- **Add a channel with a right-click** from the main window: in the channel list (*New channel…*) or on a channel (*Add a sub-channel…*), for anyone who can manage channels.
- **Admin Node** now only appears for people who have administration permissions.
- **Small windows**: the chat always keeps a usable width, the columns shrink by themselves and then return to the width you chose; no more overlapping text or vanishing *Send* button.

## 0.28.1 — maintenance (protocol 10, unchanged)

- **Server application**: the buttons at the bottom of the dashboard are aligned and grouped; *Quit* stands apart.
- API keys: the key name field, squashed and almost invisible, has its space back.

## 0.28.0 — one-click server update (protocol 10, unchanged)

- **Server application: updates install from the dashboard.** The banner offers *Update*: the download runs while the server keeps working, then the application installs and restarts together with the server.
- **Nobody is cut off without your go-ahead**: the banner shows how many people are connected and waits until you click *Install and restart*. If nobody is there, it installs right away. Clients then reconnect by themselves.
- Same protection as the client: an installer whose signature or version does not match is refused.
- For the server application, this version is still installed by hand; the next ones take one click.

## 0.27.1 — maintenance (protocol 10, unchanged)

- First version offered by the one-click update to 0.27.0 clients. Nothing changes in use.
- Server tests are isolated from any former OpenVox installation on the same PC.

## 0.27.0 — one-click update (protocol 10, unchanged)

- **Windows client: updates install from inside the application.** The banner offers *Update*: the download runs in the background, then the application closes, installs and restarts. If you are connected to a server, it waits until you click *Install and restart*.
- **Signed updates**: an installer whose signature or version does not match is refused. If something fails, the button opens the download page, as before.
- This version still has to be installed by hand; the next ones will take one click. The server application still only notifies.

## 0.26.0 — Spanish, Italian and German (protocol 10, unchanged)

- **Three new languages** for the client and the server application: Spanish, Italian and German (Settings → Language). These are machine translations: proofreading by native speakers is welcome.
- The README and this changelog exist in these languages; the installers offer the page in the Windows language (the installation wizard itself is also available in these languages). The notification-area icon menu is translated too.
- Confirming a changed fingerprint accepts the word shown in the current language (REEMPLAZAR, SOSTITUISCI, ERSETZEN…), in addition to REMPLACER and REPLACE.

## 0.25.6 — version notification (protocol 10, unchanged)

- The "once a day" check is no longer marked as done when GitHub did not answer or no release was published yet: a failure no longer blocks the notification for 23 hours. The client also re-checks hourly.

## 0.25.5 — server application (protocol 10, unchanged)

- **The server application warns about new versions**: banner in the dashboard (Download / Skip this version / Later), checked at most once a day (the server re-checks hourly since it stays open for long), checkbox and "Check now" button.

## 0.25.4 — GitHub presentation (protocol 10, unchanged)

- README: logo, badges, screenshots (French and English) and a feature list at the top of the GitHub page; this block is not included in the pages installed with the application.

## 0.25.3 — documentation (protocol 10, unchanged)

- `deploy/windows`: guide and install script made generic (no more reference to one particular host or server).

## 0.25.2 — deployment scripts (protocol 10, unchanged)

- **`deploy/windows`**: the install script still looked for the old key prefix (`OVX-`) and so never showed the first-start administrator privilege key (`RFC-…`); fixed. The log is set aside beyond 5 MB. The guide is refreshed (old protocol section removed, pointers to the server application and the releases page).

## 0.25.1 — GitHub repository (protocol 10, unchanged)

- The new-version notification now queries the `caterkiller2006/riftcom` repository. `.gitignore` also excludes `.lnk` shortcuts.

## 0.25.0 — publication (protocol 10, unchanged)

- **Project ready for GitHub**: MPL-2.0 licence (`LICENSE`), `SECURITY.md`, `CONTRIBUTING.md`, issue templates, `.gitignore` (which keeps keys and local settings out).
- **GitHub Actions**: tests on every change (`ci.yml`); for each `vX.Y.Z` tag, the Windows installers of the client and the server application are built and published (`release.yml`).
- **Client: new-version notification** — banner inside the application (Download / Skip this version / Later), checked at most once a day, adjustable and testable on demand in Settings. One-click automatic update will follow.

## 0.24.3 — installer (protocol 10, unchanged)

- **The taskbar pin survives updates** (client and server application): the installer sets the pinned shortcut aside before uninstalling the old version, then puts it back. Protection applies from the *next* update on (the old version's uninstaller has to know about it).

## 0.24.2 — fixes and improvements (protocol 10, unchanged)

**Server application**
- **An API key = its own identity**: its **name becomes its nickname** on the server and you pick its **role** at creation (the "api" role is no longer mandatory). Several APIs can be told apart in the logs and in the list of connected users.
  A dot shows whether each key's connection works. For custom rights, create a role in the Admin Node first.
- **API calls are in the server log**, with the key's name.
- **Logs on disk with rotation** (`logs\`, 5 MB per file, 6 files at most, i.e. 30 MB) and an **Open the logs folder** button.
- API keys created earlier keep working (role "api"; they reconnect with their name as nickname).

**Client**
- **Direct connection**: *Save this server in the Server Hub…* button, which opens the Hub with the form filled in.
- **The audio bar at the bottom (mic, headset, threshold, volume, disconnect) stays visible on every page**: Whisper, Server Hub and Admin Node.
- **Channel list**: users are sorted by the weight of their highest role (an admin above a pilot), then alphabetically.
- **Server Hub**: you can connect to another server without going back to the voice client; a warning says it disconnects you from the current one.

## 0.24.1 — fix (protocol 10, unchanged)

- **Collapsed menu: logo and icons fixed** (the logo is no longer distorted, icons are centred in their highlight; the private-message badge is kept).
- **English: confirming a changed fingerprint** only accepted "REMPLACER" although the screen asked for "REPLACE": both are now accepted.
- **Documentation**: README and changelog rewritten, in French and English. The installers copy them next to the program (HTML pages) and offer to open them at the end of installation.

## 0.24.0 — milestone 24 (protocol 10, unchanged)

**Adjustable layout**
- The left menu can be **collapsed to icons**; the right panel (inspector) can be **hidden**.
- **Splitters can be dragged with the mouse** (menu, channel list, inspector); double-click = original size; keyboard arrows; choices are remembered.

## 0.23.1 — fix (protocol 10, unchanged)

- **Fixed: role colours, indentation and dots had disappeared** in the Admin Node and elsewhere (a technical side effect of themes).
- **Name and colour of the administrator role can be edited**: a role with all permissions can rename and recolour any role, including its own ("Admiral", "Big boss"…).
  Its priority and rights stay frozen; the server refuses anything else.
- Update the server to benefit from role renaming.

## 0.23.0 — milestone 23 (protocol 10, unchanged)

**Themes**
- Four built-in themes (**Riftcom sombre**, **Cendre**, **Indigo**, **Clair**), chosen in Settings with instant preview.
- **Custom themes**: a folder with a `theme.css` file, no tools and no recompilation; "Themes folder" button in Settings. Guide in the README.
- **Role colours always readable**: the text of an almost black (or almost white, or pastel) role is lightened or darkened according to the theme; the dot keeps the true colour.

## 0.22.0 — milestone 22 (protocol 10, unchanged)

- **Selecting several people**: Ctrl + click (add / remove) and Shift + click (range).
- **Whispers**: add a selection or a channel (its occupants) to a profile, or create a profile with these people (16 recipients at most).
- **Bulk roles**: give or remove a role for a selection, a channel's occupants, or a single person, with a summary.

## 0.21.0 — milestone 21 (protocol 10, unchanged)

- **REST API built into the server application**: "REST API (HTTPS)" card on the dashboard (enable, port, network access, API keys created and revoked with one click,
  certificate fingerprint). It restarts with the server and gives itself the `api` role. `riftcom-api` remains available as a standalone program.

## 0.20.0 — milestone 20 (protocol 10, unchanged)

- **Private messages**: the other person's avatar is shown.
- **Keys**: names follow the real keyboard layout (AZERTY included: "&", "é", "!"…); more keys can be used (Pause, Num Lock, media keys…).
- **Remembered password**: no more silent failure (the Windows vault is re-read after saving, and problems are explained).
- **Noise reduction** (option in Settings, local computation, off by default).

## 0.19.0 — milestone 19 (protocol 10, unchanged)

- **REST API over HTTPS: `riftcom-api`**: channels, users, roles, privilege keys, export / import; revocable API keys; the server re-checks every action.
- **Whisper profile sharing**: export and import (without the keys).

## 0.18.0 — milestone 18 (protocol 10)

- **The project becomes Riftcom**: new name, new icons. Data from the previous installation is **copied** at first launch (identity, known servers, settings;
  server side: key, channels, roles, identities). The installers uninstall OpenVox without touching data.
- **Combined shortcuts** (up to 4 keys) for push-to-talk and whispers; new **Mute microphone** and **Deafen** shortcuts.
- **An administrator can give themselves roles** of lower priority than their own.
- **Privilege keys from the application** (Admin Node › Keys and import/export).
- **Channel JSON export / import**, merge or replace, all or nothing.
- **`riftcom-ctl`**: command-line tool to automate a server; `api` role by default.
- Protocol 10: rebuild the server and clients together.

## 0.17.0 — milestone 17 (protocol 9)

- **Roles re-read from `riftcom_identities.json`**: a manual change is applied immediately, without restart, including for connected people.
- **An administrator can add a role to another administrator** (never remove one).
- **Silenced**: microphone crossed out in red. **"X muted you"**: you are told when someone mutes you on their side.
- **Microphone level** adjustable (0 to 300 %), with live preview.
- Protocol 9.

## 0.16.1 — fixes (protocol 8, unchanged)

- Windows server: false "the firewall does not let the port through" warning fixed.
- Windows server: the language selector no longer reverts to the previous language.

## 0.16.0 — milestone 16 (protocol 8, unchanged)

- **Server Hub**: optional password per server (kept in the Windows credential vault, never in settings); **favourite server** and automatic connection at launch.
- Windows server: the role list updates live; fewer antivirus alerts (no more PowerShell or encoded commands).

## 0.15.0 — milestone 15 (protocol 8, unchanged)

- **French / English translation** of the client and the server application (automatic, French or English), extensible with a dictionary file. Nicknames, channel and role names and messages are never translated.
- Dedicated server icon. Installers in French and English.

## 0.14.0 — milestone 14 (protocol 8, unchanged)

- **Riftcom Server for Windows**: no console, notification-area icon, first-run wizard, dashboard, automatic firewall rule, installer.
  Data from a script-based installation (`C:\Riftcom\data`) is taken over.
- Client: "Minimize to the notification area".

## 0.13.0 — milestone 13 (protocol 8)

- **Notification area**: the client can be minimised without disconnecting (voice, push-to-talk and whispers keep working).
- **Server Hub**: list of your servers.
- **Bans**: list and "Lift the ban" in the Admin Node.

## 0.12.0 — milestone 12 (protocol 7)

- **Move a whole role** to a channel.
- **Change your own nickname** (the nickname from the connect screen keeps priority, unless one is imposed).
- **Avatars** (images cropped and reduced, kept in the server's memory only).

## 0.11.0 — milestone 11 (protocol 6)

- **Forced moves** (one or more people, even into a closed or full channel) and **imposed silence** (a person, a channel, a role); multi-selection and drag and drop.
- New `move_users` and `mute_users` permissions to grant in the Admin Node on an existing server.

## 0.10.0 — milestone 10 (protocol 5)

- **Admin Node**: channel management and graphical role and permission editor, with server-side safeguards.
- Channel passwords stored hashed.

## 0.9.0 — milestone 9 (protocol 4)

- Whisper recipients remembered by **identifier** (renaming no longer breaks anything).
- **Private messages** in tabs, nothing kept on the server.
- Version numbers displayed (client and server).

## Before

Milestones 1 to 8: protocol and encrypted UDP relay, console client, password, channels and chat, desktop application, push-to-talk, automatic reconnection, identities, roles and permissions,
whispers and forced announcements, incompatible-version warning, Windows deployment.
