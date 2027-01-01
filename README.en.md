<!-- gh:start -->
<p align="center"><img src="docs/images/logo.png" width="112" alt="Riftcom logo"></p>
<h1 align="center">Riftcom</h1>
<p align="center"><strong>Free, lightweight, self-hosted voice chat.</strong><br>An alternative to TeamSpeak 3, written in Rust.</p>
<p align="center">
  <a href="https://github.com/caterkiller2006/riftcom/releases/latest"><img src="https://img.shields.io/github/v/release/caterkiller2006/riftcom?label=version&color=2f7fd6" alt="Latest version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-2f7fd6" alt="MPL-2.0 license"></a>
  <a href="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml"><img src="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml/badge.svg" alt="Tests"></a>
  <img src="https://img.shields.io/badge/Windows-client%20%2B%20server-2f7fd6" alt="Windows">
  <img src="https://img.shields.io/badge/Linux-server-2f7fd6" alt="Linux">
  <img src="https://img.shields.io/badge/Android-client-2f7fd6" alt="Android">
</p>
<p align="center"><a href="README.md">Français</a> · <a href="README.en.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.it.md">Italiano</a> · <a href="README.de.md">Deutsch</a> · <a href="CHANGELOG.en.md">Changelog</a></p>

<p align="center"><img src="docs/images/en-client.png" alt="The voice client: channels, users sorted by role, inspector" width="880"></p>

**Why Riftcom?** A server of your own, with no subscription or third-party account, in a single executable.

- 🔒 **Encrypted communications** between each client and the server (ChaCha20-Poly1305), server identity checked by fingerprint.
- 🎙️ **Opus voice** with voice detection or push-to-talk, noise reduction, echo cancellation, mic gain.
- 🗣️ **Whispers** by hotkey (to people, channels or roles) and **forced announcements**.
- 🛡️ **Roles and permissions** editable on the fly, administration from the client (*Admin Node*), bans, protected channels.
- 🗂️ **Several servers at once**, each in its own tab, with the mic following the tab on screen.
- 🎵 **Soundboard**: your sounds by click or hotkey, to your channel or a whisper profile.
- 🖼️ **Customizable server**: name, icon, banner and welcome message.
- 🐧 **Windows or Linux server**, with an install script or Docker (PC and 64-bit ARM).
- 📱 **Android app**: voice with the screen off, chat, private messages, soundboard and a *Hold* button on the lock screen.
- 🔌 **REST API** (HTTPS) and command line for automation.
- 🎨 **Themes** (Riftcom dark, Cendre, Indigo, Clair…), interface in **French, English, Spanish, Italian and German**.

| | |
|---|---|
| <img src="docs/images/en-whisper.png" alt="Whisper profiles"><br><sub>Whispers by hotkey</sub> | <img src="docs/images/en-hub.png" alt="Server Hub"><br><sub>Server Hub: your servers, one click away</sub> |
| <img src="docs/images/en-soundboard.png" alt="Soundboard"><br><sub>Soundboard: your sounds, by click or hotkey</sub> | <img src="docs/images/en-server.png" alt="Admin Node"><br><sub>Your server, your style: name, icon, banner</sub> |
| <img src="docs/images/en-admin.png" alt="Admin Node"><br><sub>Admin Node: roles and permissions</sub> | <img src="docs/images/en-theme-clair.png" alt="Light theme"><br><sub>Themes: here "Clair" (light)</sub> |

**Download**: the Windows installers (client and server application) are on the [Releases](https://github.com/caterkiller2006/riftcom/releases/latest) page.
Windows will show a SmartScreen warning (installers are not signed yet): "More info", then "Run anyway".

The Linux server is installed with a script or Docker: see [Install a server on Linux](#install-a-server-on-linux).

**Android**: [download the app](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) (Android 8 or later), then follow [these steps](#install-the-client-on-android).
<!-- gh:end -->

# Riftcom

Riftcom is a **free, lightweight, self-hostable** alternative to TeamSpeak 3: voice channels, chat, private messages, whispers, announcements,
roles and permissions, all encrypted. It is written in Rust and released under the MPL-2.0 licence.

This document is for people who **use** Riftcom and people who **run** it. What changed in each version is listed in `CHANGELOG`.

*Note: the application itself is available in French, English, Spanish, Italian and German (the Spanish, Italian and German translations are machine-made: proofreading by native speakers is welcome). User content (nicknames, channel and role names, chat messages) is never translated.*

## Contents

1. [What is included](#what-is-included)
2. [Quick start](#quick-start)
3. [Using the client](#using-the-client)
4. [Running a server](#running-a-server)
5. [Automation: `riftcom-ctl` and REST API](#automation-riftcom-ctl-and-rest-api)
6. [Customising: themes and layout](#customising-themes-and-layout)
7. [Files to back up](#files-to-back-up)
8. [Security](#security)
9. [Versions and updates](#versions-and-updates)
10. [Troubleshooting](#troubleshooting)
11. [Building from source](#building-from-source)

## What is included

| Program | Purpose |
|---|---|
| **Riftcom** (client) | The desktop application: connect, talk, chat, administer. |
| **Riftcom for Android** | The client on your phone: channels, voice, chat and private messages, even with the screen off. |
| **Riftcom Server** | The Windows server as an application: notification-area icon, first-run wizard, dashboard, automatic firewall rule, built-in REST API. |
| **Linux server** | The same server for a VPS, a Raspberry Pi or a Linux PC: systemd service or Docker image (x86_64 and 64-bit ARM). |
| `riftcom-server` | The same server on the command line (Windows, Linux), for scripts and headless machines. |
| `riftcom-ctl` | Command-line tool to automate a server (channel export and import, privilege keys). |
| `riftcom-api` | Standalone REST (HTTPS) service, for a server without the application or on another machine. |
| `riftcom-client` | Command-line client without advanced audio: useful for testing. |

## Quick start

### Install and run a server (Windows)

1. Install **Riftcom Server** (no administrator rights needed) and start it.
2. The **wizard** asks for a password (or "open server"), the UDP port (9987 by default) and whether the server starts with Windows.
3. **Windows asks permission to open the port in the firewall: accept.** Refused? The server runs, but nobody can reach it from outside:
   use the "Repair firewall rule" button on the dashboard.
4. If the server is behind a router, **forward the chosen UDP port** to the server's computer.
5. The wizard shows the server **fingerprint** (give it to your users) and a single-use **administrator privilege key**: write it down, you will enter it in the client.

Day to day: icon next to the clock, left click = window, right click = Open / Change port… / Quit. The window's close button **does not stop** the server
("Quit" does: users are then disconnected). Changing the port or password is done on the dashboard (Settings, Apply): the server
restarts, clients reconnect by themselves, and if the new port cannot start the previous setting is kept.

### Install a server on Linux

Everything is then set from the client (Admin Node), except the port and password. The REST API is not yet provided in the Linux version.

**With systemd** (Debian, Ubuntu, Fedora…):

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install.sh
    sudo bash install.sh

The script asks for a name, a port and a password, then shows the server's **fingerprint** and the single-use **administrator key**. The server runs under its own account, without administrator rights, and restarts with the machine. Open the **UDP port** in the firewall (and at the hosting provider if it has one).

    sudo riftcom-admin add            (one more server, with its own port and data)
    sudo riftcom-admin list
    sudo riftcom-admin key main       (new administrator key for the server "main")
    sudo riftcom-admin log main
    sudo riftcom-admin update         (latest version; the previous one comes back if a server does not restart)

To change the port: `/etc/riftcom/<name>.env`; the password: `/etc/riftcom/<name>.password`; then `sudo systemctl restart riftcom-server@<name>`.

**With Docker**: you need Docker **and its Compose plugin** (`docker compose version` must answer). If it is missing, the script offers to install it on Debian, Ubuntu and Mint; elsewhere, see [Docker's page](https://docs.docker.com/compose/install/linux/).

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install-docker.sh
    sudo bash install-docker.sh

The script asks for a name, a port and a password, then shows the **fingerprint** and the single-use **administrator key**. After that:

    sudo riftcom-docker update          (latest version; the previous one comes back if a server does not start)
    sudo riftcom-docker list            (list of servers)
    sudo riftcom-docker stop main       (stop)
    sudo riftcom-docker start main      (start)
    sudo riftcom-docker restart all     (restart all the servers)
    sudo riftcom-docker log main        (follow the log)
    sudo riftcom-docker key main        (new administrator key)
    sudo riftcom-docker password main   (change the password)
    sudo riftcom-docker port main 9990  (change the UDP port)
    sudo riftcom-docker add             (one more server)

The settings are in `/opt/riftcom/<name>`, and the data is in a Docker volume that neither an update nor a removal erases.

**Server already started by hand** with `docker run`: `sudo riftcom-docker adopt <container>` takes it over with its data, port and password. Then check from the application: the script offers to delete the old container if everything works, or to put it back.

**Without the script**: start from [`compose.yaml`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/compose.yaml) and its [`.env.example`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/.env.example). To update, in their folder:

    docker compose pull
    docker compose up -d

Note: Docker opens its ports itself, without going through the `ufw` rules.

**Settings** through variables: `RIFTCOM_PORT`, `RIFTCOM_PASSWORD` or `RIFTCOM_PASSWORD_FILE` (file containing the password), `RIFTCOM_NO_PASSWORD=1` (open server), `RIFTCOM_LOG_CHAT=1`, `RIFTCOM_DATA` (data folder).

**Moving from Windows**: install the Linux server, stop both, then copy the `riftcom_*` files from the Windows data folder into the Linux one, replacing its own. The server keeps its fingerprint, channels, roles and bans. With systemd, then give the files back to the server's account: `sudo chown -R riftcom:riftcom /var/lib/riftcom/<name>`. Do not leave both running with the same key.

### Several servers on the same computer

In the server application, *New server* adds one, with its own name and UDP port. Each has its own password, slots, channels, roles, bans, log and privilege key: being an administrator or banned on one changes nothing on the other. You can start from the channels and roles of an existing server; people and their roles are not copied.

Each server is configured, stopped and started separately. Remember to forward **each UDP port** on your router. *Remove this server…* makes it disappear from the application but keeps its folder. Updates apply to all servers at once.

### Connect with the client

1. Install **Riftcom**, start it, and allow microphone access if Windows asks (Settings > Privacy > Microphone > "Let desktop apps access your microphone").
2. Enter the server **address** (`my-server.com` or `192.168.1.42:9987`), your **nickname** and the server **password**.
3. **First connection**: the application shows the server **fingerprint**. **Compare it with the one the administrator gave you**, then confirm: it is remembered.
   If it changes later, Riftcom warns you and **never accepts it automatically**.
4. To become an administrator (or receive a role): enter the **privilege key** in its field. It works only once.

### Install the client on Android

You need Android 8 or later and a 64-bit processor (almost every phone since 2017).

1. On the phone, download [`riftcom-android.apk`](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk), then open the file.
2. Android asks you to **allow your browser to install apps**: accept, then go back. Play Protect may also warn that it does not know the app: it does not come from the Play Store.
3. Add your server with its address, then **compare the fingerprint** shown with the one given by the administrator. Allow the microphone and notifications.

Voice keeps working with the screen off. With *Hold to talk*, the Riftcom notification opens a large button, even on the lock screen. Server administration remains on PC.

**Sounds**: if your role has the `soundboard` permission, the *Sounds* tab plays audio files from your phone. Tap a tile to send it, tap it again to stop it; *Just for me* sends it to nobody. *Edit* sets the name, color, volume and who hears it: your channel, or a channel, a role or a person to whisper it to. These sounds are separate from those on the PC.

**Whispering**: tap a person or a channel, then *Whisper*. A purple bar appears above the microphone: hold it to talk; **+** adds people, channels or roles. When someone whispers to you, it offers to reply. Your role needs the `whisper` permission.

The phone has its own identity: for the server it is one more person, who needs their own roles.

A phone shortcut on the **volume keys** (torch or camera on a double press) may not respond while Riftcom is connected: Honor and Huawei, for example, then keep these keys for adjusting the sound, as during a call or music. It comes back as soon as you leave the server.

**Updates**: the app asks GitHub, on opening and at most once an hour, whether there is a new version. It shows it in *My servers* and *Settings*, and installs nothing without your consent. It has its own version numbers: see its [changelog](https://github.com/caterkiller2006/riftcom/blob/main/apps/android/CHANGELOG.md) (in French).

### Command-line server

    set RIFTCOM_PASSWORD=mysecret             (PowerShell: $env:RIFTCOM_PASSWORD="mysecret")
    riftcom-server                            (or --no-password for an open server; --help for everything)
    riftcom-server token commissioner         (creates a single-use privilege key for the role "commissioner")

The log shows arrivals, departures, channel changes, mute/deafen, refusals and blocks (times in UTC). Chat content only appears there if you start the server
with `--log-chat`, and private-message content never does.

## Using the client

### Channels, chat and status

Click a channel to join it; right-click for more actions. The chat is that of the channel you are in. The bottom buttons mute your microphone and your headset (the server
sees it: an icon appears next to your name). If a channel is password-protected, the password is asked on entry (a padlock shows it).
The **volume of each person** (0 to 200%) is set in the inspector, on the right, and is remembered on this computer. At 200%, they sound about twice as loud.

**Event sounds** (Settings → *Sounds*): entering a channel, someone joining or leaving your channel, disconnection, and private messages (off at first). Four styles to choose from, a separate volume, and your own file instead of any sound (5 seconds at most). A group moved at once makes a single sound, and nothing plays while deafened.
If someone **mutes you on their side**, you are told (icon and message); only you know, the server keeps nothing.

**Soundboard** (*Soundboard* menu): a grid of buttons, from 1 × 1 to 8 × 8. Each slot has a name, a color, a sound (WAV, MP3… 30 seconds at most, or 5 minutes with the `long_sounds` permission), a volume, a key that also works in game, and its **destination**: your channel or one of your Whisper profiles. The microphone is muted during the sound, unless you untick the option on the slot. Clicking a slot sends the sound; the key is optional. *Listen just for me* sends it to nobody; *Stop* stops everything. One sound at a time. With *Edit*, you set up the slots and can export or import the grid, sounds included but **without the keys**. The menu only appears if your role has the `soundboard` permission. While muted or silenced, you cannot send anything.

**Several connections at once**: the **+** button, next to the server name, opens a new tab, to another server or to the same one. Eight tabs at most. Each tab has its own channel and chat. **Your microphone only speaks in the active tab** (the one with the green microphone); you still hear the others, at the volume you choose at the top right. Whispers and announcements keep their normal volume. Drag a tab to change the order. To switch tab, click it or choose a key (Settings → *Keyboard shortcuts*), which also works in game. Whispers and the soundboard go out from the active tab; muting the microphone or headset only affects that tab. In the other tabs, a speaker shows that someone is talking, a blue dot a new message. Microphone and headset are muted tab by tab: the crossed-out icon shows on each tab concerned.

To connect **twice to the same server**, your role needs the `double_connection` permission. Two connections at most per server. Others then see you twice, with a small **2** on the second line; you do not hear yourself. Each connection uses one place on the server. A ban or a silence applies to both; a kick or a move only to the line it targets. The server cannot tell one computer from two: with this permission, the same identity can also be used on two computers.

### Transmit mode, microphone and shortcuts (Settings)

- **Voice detection** (adjustable threshold with a level bar) or **push-to-talk**: one key, a key combination (up to 4) or a mouse button (3 to 5).
  It works even when a game is in the foreground. If the game runs "as administrator", run Riftcom as administrator too.
- **Microphone level** (0 to 300 %) and **noise reduction** (computed on your computer, off by default): live preview while adjusting, "Cancel" restores the previous state.
- **Echo cancellation** (off by default): if you listen on speakers, it removes the voices and sounds played by Riftcom from your microphone. It does not affect the sound of games or other software; with a headset, leave it off.
- **Mute microphone and Deafen (headset) shortcuts**, with a key or a combination. A given combination can only be used for one action; key names follow your keyboard layout (AZERTY included).
- **Automatic reconnection**: if the server stops answering for 8 seconds, Riftcom retries by itself (with growing delays), puts you back in your channel with your mute/deafen state, and stops if
  the server's password or identity has changed. The yellow banner's "Cancel" button gives up.

### Nickname, avatar and identity

Click your name (bottom) to **change nickname**, and "Change avatar" in the inspector to pick one (PNG, JPEG or WebP) and frame it. You can also choose it in Settings, even when not connected. The avatar is kept **in the server's memory only**
and disappears when you leave. The nickname typed on the connect screen takes priority at each connection, unless an administrator imposed one on you.

Your **identity** is a key created at first launch: `identity.key`. It carries your roles and proves who you are: **back it up, never share it**, and copy it to change computer.
Roles, bans and imposed nicknames are attached to it: changing nickname, address or PC without it bypasses nothing.

### Whispers and forced announcements

**Whisper** menu. A **profile** links a **key** (your choice) to **recipients**: users, channels or roles. While you hold the key, your voice goes
to them **instead of** your channel; it returns there as soon as you release. You can have 8 profiles, each with a different key (and different from the push-to-talk key).
- Recipients are remembered by **identifier**: nickname changed, channel renamed, reconnection… the profile follows. An absent recipient is greyed out but kept. They are specific to each server.
- You need the `whisper` permission. A **forced announcement** also needs `whisper_forced`: it is heard **even with the headset muted**, even if the person muted your transmitter on their side,
  and appears as a **banner inside the application** ("Announcement — Race director Marc"), never as a window over a game. The sender's local volume is ignored: the announcement is heard at 100% or more.
- When someone whispers to you, their avatar is **ringed in the color of their role** in the list and a speaker appears next to their name (a megaphone for a forced announcement). Only the recipients see it.
- **Shortcuts**: right-click a user, a role or a channel → "Whisper to…" to add it to a profile or create a profile. **Ctrl + click** adds a person to the selection, **Shift + click** takes a range:
  right-click the selection (or a channel, for "the people present") to add everyone at once (16 recipients per profile at most).
- **Sharing your profiles**: "Share my profiles" section of the Whisper menu. The export file contains names, the "forced announcement" option and the recipients **of the current server**, **never the keys**;
  your friend imports it, picks their own keys, and nothing is overwritten (a taken name becomes "Name (2)"). Useful between people on the same server.

### Private messages

Double-click a user, or right-click → "Send a private message…". Each conversation has its own **tab**. The server **relays without keeping anything** and never writes the content to its log;
the history only lives in the application for the session (it disappears when the tab is closed, on disconnection or when you change server).
To be honest: encryption goes from each client to the server, **not end to end** — do not use it for anything that must stay secret even from the server's administrator.

### Server Hub

The list of your servers (name, address, optional nickname). A server can have its **password remembered**: it is stored in the **Windows credential vault**, never in Riftcom's settings.
A **favourite server** (star) can be joined automatically at launch. If the vault refuses or cannot find the password, the application explains and lets you type it again.

- **Adding a server from the direct connection screen**: the *Save this server in the Server Hub…* button opens the Hub with the form already filled in (address, nickname, typed password).
  Nothing is saved until you confirm; the password, if you keep it, goes to the Windows vault.
- **Switching server from the Hub**: "Connect" is available even when you are connected elsewhere. Riftcom warns you that it will disconnect you from the current server, then switches in one step.
- **Sorting**: drag a row up or down. The order is remembered.
- **Name and icon**: the Hub, the tabs and the channel list show those of the server, even offline for the Hub. If you give a server your own name, yours is shown. The banner can be hidden in the Settings.

### Notification area

"Minimize to the notification area" (or, if you set it so, the window's close button) hides the window **without disconnecting you**: voice, push-to-talk and whispers keep working. Right-click the icon: Open / Quit.

### Language

Settings → Language: automatic (Windows language), French, English, Spanish, Italian or German. Nicknames, channel and role names and messages are **never** translated.
More languages are added with a simple dictionary file (`ui/lang/`, see the README in it in the sources).

## Running a server

### Roles and permissions

A **role** groups permissions and has a **priority** (from 1 to 1000; the higher, the more powerful). Golden rule: **you can only act on people or roles with a priority strictly lower than yours**, and you can only grant
permissions you hold yourself. The server decides everything: the interface only sends it requests.

| Permission | Allows |
|---|---|
| `kick` / `ban` | kick / ban an identity |
| `rename_users` | impose a nickname, remove an avatar |
| `manage_groups` | create and edit roles, assign them, create privilege keys |
| `manage_channels` | create, move, delete channels, import / export the list |
| `whisper` / `whisper_forced` | whisper / make forced announcements |
| `bypass_channel_access` | enter channels reserved to certain roles |
| `move_users` / `mute_users` | force-move / silence |
| `edit_welcome` | edit the welcome message |
| `soundboard` | use the soundboard: show its menu and send sounds |
| `long_sounds` | send soundboard sounds longer than 30 seconds, 5 minutes at most |
| `double_connection` | open a second connection to the same server, in another tab |
| `edit_server` | customize the server: name, icon, banner, number of slots |
| `reserved_slot` | enter when only reserved slots are left |
| `*` | all permissions, including those added later |

- **Becoming administrator**: the privilege key from the first start. To give someone else a role: Admin Node → *Keys and import/export*, or `riftcom-server token <role>`,
  or, once the role is assigned, from the inspector or a right-click. A key (`RFC-…`) is single-use and shown only once.
- **Giving yourself roles**: an administrator can give themselves roles of lower priority (drivers, team A…) and remove them, which lets them use those roles in whisper lists. They can neither remove their own administrator role,
  nor remove a role from another administrator (adding one is fine).
- **Displayed role**: next to a nickname, it is the role with the highest priority. If tied, the one granting the most permissions, then the first in alphabetical order.
- **Name and colour of the administrator role**: an administrator with all permissions can rename and recolour **any** role, including their own ("Admiral", "Big boss"…). Its priority and rights stay frozen.
- **Readable colours**: if a role's colour is too close to the theme's background (almost black on dark, pastel on light), the **text** of its name is lightened or darkened automatically; the dot keeps the true colour.
- There is always at least one role with all rights. Deleting a role removes it immediately from those who had it, and a role still reserved by a channel cannot be deleted.

### Admin Node (in the client)

The **Admin Node** entry only appears for anyone with `manage_channels` (*Channels* tab), `manage_groups` (*Roles and permissions* tab), `ban` (*Bans* tab), `edit_welcome` (*Welcome message* tab), `edit_server` (*Server* tab). To add a channel without opening it: **right-click** in the channel list → "New channel…", or on a channel → "Add a sub-channel…" (`manage_channels`).
- **Channels**: create (at the root or under another channel, up to 8 levels), rename, set slots and bitrate, move up / down, nest under a channel or take out, delete, choose the **arrival channel**,
  reserve for roles, set or remove a password. Channel passwords are **stored hashed**: nobody can read them back, not even an administrator. A deleted channel number is never reused.
  You cannot delete the arrival channel, nor a channel that has sub-channels; deleting a channel sends its occupants to the arrival channel.
- **Roles**: create, edit (display name, colour, priority, permissions), delete. "Silence / Allow speaking" buttons to silence the members of a role.
- **Bans**: list (nickname, reason, author, date) and "Lift ban".
- **Keys and import/export**: create a privilege key for a role; export or import the channel list as JSON (see below).
- **Welcome message** (`edit_welcome`): text shown to everyone when they connect, in the chat or in a window to close. `{pseudo}` is replaced by the person's nickname; an empty text removes the message. 880 bytes at most. It is not shown again after an automatic reconnection.
- **Server** (`edit_server`): the **name**, **icon** and **banner** that connected people see, and the number of **slots** (2 to 512). Some slots can be **reserved**: when only those are left, only roles with `reserved_slot` can enter. A double connection and an API key each take one slot; lowering the number of slots does not kick anyone. Images are reduced before sending. For the banner, you choose the part to show (a frame five times wider than high, ideally 1200 × 240). The banner can open a web page: its address is shown in full and confirmed first.

### Moderation: moving and silencing

- **Move** (`move_users`): select one or more people (Ctrl / Shift + click) then "Move…", or drag them onto a channel, or right-click a channel → "Move here" / "Move a role here".
  The move is **forced**: password, required role and slot count are ignored. Each person is notified.
- **Silence** (`mute_users`): one person, all occupants of a channel, or all connected members of a role. They hear the others and know why they cannot be heard. Silence follows the **identity**
  (reconnecting does not lift it) but not a server restart.
- **Give or remove a role for several people** (`manage_groups`): same places (right-click on the selection, a channel or a person). The server re-checks each request and tells you how many people were affected.
- In every case, people of equal or higher rank are ignored, and the summary says so.

### Server files and manual editing

Data folder: `%APPDATA%\Riftcom Server` (application install) or `C:\Riftcom\data` (old scripts). On Linux: `/var/lib/riftcom/<name>`, or the `/data` volume with Docker.
- `riftcom_channels.json` — channels (sub-channels in `children`, `max_users`, `bitrate_kbps`, `default_channel`, protection with `access.password` and `access.groups`).
  Any unknown field is refused to catch typos; a password written in clear by hand is still accepted and hashed at the application's first save.
- `riftcom_groups.json` — roles, priorities, permissions (editable from the Admin Node).
- `riftcom_welcome.json` — welcome message (editable from the Admin Node).
- `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` — the server's name, slots, link and images (editable from the Admin Node).
- `riftcom_identities.json` — who has which roles, imposed nicknames, bans. It can be edited **while the server is running**: it is re-read on every change, connected people are updated immediately,
  and invalid JSON leaves the previous state in place (the log reports it).
- `riftcom_tokens.json` — pending privilege keys (never stored in clear).
- `server_settings.json` — port, server password (**in clear**: do not share it).
- `logs\riftcom_server.log` — the application server's log, with the date (UTC) on each line. See "Logs" below.
- `servers\2`, `servers\3`… — the application's other servers, with the same files in each folder. A removed server is kept in `servers\removed-…`.

### Logs

The server application writes its log to `logs\` (in the data folder). The dashboard's **Open the logs folder** button goes straight there.
**Rotation is automatic**: when `riftcom_server.log` reaches 5 MB it becomes `riftcom_server.log.1` (earlier ones shift up); at most 5 archives are kept and the oldest are deleted.
Logs therefore never exceed **30 MB** (6 files). Chat content and private messages are not in it. API calls are recorded with the key's name.

### Channel JSON export / import

Admin Node → *Keys and import/export* (`manage_channels` permission). The format is that of `riftcom_channels.json`, with these conveniences:
- `id` is optional; channels are recognised by their **name path** (`Race › Pit A`); a missing field takes its default value; `"default": true` marks the arrival channel;
- `access.password` may be written in clear (the server hashes it); **without** a password in the file, the old one is **kept**; the export only includes (hashed) passwords on request, and such an export is a secret;
- access roles (`access.groups`) are always those of the file and must exist;
- **Merge** creates and updates without deleting anything; **Replace** also deletes channels missing from the file;
- **all or nothing**: a single error and nothing is changed, the message says where. A file is at most 96 KB.

## Automation: `riftcom-ctl` and REST API

For a "program" account, you create a role (the `api` role exists by default on a new server, with only the `manage_channels` permission; add what you need) and give it a privilege key.
**Every action is re-checked by the server** against the role's rights: the API has no power of its own.

### `riftcom-ctl` (command line)

    riftcom-ctl srv.example.com:9987 --password SECRET --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-BBBB-... whoami
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels export channels.json
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels import channels.json --replace
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... token create commissioner

The tool keeps its own identity in `riftcom_api.key` (protect it like a password: it carries the role). **The server fingerprint must be supplied the first time** (`--fingerprint`) and is never accepted
automatically if it changes. The password can also come from the `RIFTCOM_PASSWORD` variable. Exit code 0 = success.

### REST API (HTTPS)

**In the Windows server application (recommended)**: dashboard → **REST API (HTTPS)** card.
1. Tick *Enable API* (TCP port 8443 by default; *Reachable from the network* opens it to the whole network, otherwise only this computer can use it), then *Apply*.
2. The application connects to the local server by itself. **Each key has its own connection**: its **name becomes its nickname** on the server and the **role** you choose sets its rights.
3. *Create a key* for each calling program: give it a name (for example `sms`) and pick its role (`api` by default: channel management and nothing else). It is shown **only once** (only its fingerprint is kept) and can be revoked with one click.
   For custom rights, **create a role first** in the Admin Node (`api_sms`, for example): it then appears in the list. The server log then reads "API “sms” GET /v1/channels -> 200", and the list of connected users shows "sms" with its role.
   A green dot next to each key shows that its connection to the server works; otherwise the reason is shown (role deleted, connection lost…).
4. The **HTTPS certificate fingerprint** is shown: clients must check or pin it.

Network open: also open the TCP port in the Windows firewall (the application only manages the UDP voice rule). If the TCP port is already taken, the previous setting is kept and the error is explained.

**Standalone (`riftcom-api`)**:

    riftcom-server token api                      (privilege key for the service's first connection)
    riftcom-api key new my-site                   (API key for a calling program, shown only once)
    riftcom-api myserver.com:9987 --password SECRET --token RFC-XXXX-... --fingerprint AAAA-BBBB-... --self-signed --listen 127.0.0.1:8443

HTTPS is built in: `--cert` / `--key` for an existing certificate (Let's Encrypt for example), or `--self-signed` (SHA-256 fingerprint shown: pin it with `curl --pinnedpubkey` or `--cacert riftcom_api_cert.pem`).
By default the service only listens on `127.0.0.1`; no plain HTTP. If the connection to the Riftcom server is lost, the service stops: restart it with a scheduled task.

**Authentication**: `Authorization: Bearer RFA-…` on every request (otherwise 401). One key per program, revocable; the log shows which key did what, never the content of requests.

**Routes** (JSON; `{id}` = channel number; a user is designated by session number or by the stable 16-character hexadecimal identifier):

| Method and route | Purpose |
|---|---|
| `GET /v1/me` | the service's roles and permissions, server version |
| `GET /v1/channels`, `GET /v1/channels/{id}` | channels (tree by `parent`, access roles, occupants) |
| `POST /v1/channels` | create: `name`, `parent` (number or `null`), `max_users`, `bitrate_kbps`, `password`, `groups` |
| `PATCH /v1/channels/{id}` | edit (optional fields; `password: null` removes protection) |
| `POST /v1/channels/{id}/move` | `{ "parent": n \| null, "index": k }` |
| `POST /v1/channels/{id}/default` | arrival channel |
| `DELETE /v1/channels/{id}` | delete |
| `GET /v1/channels/export[?passwords=true]`, `POST /v1/channels/import[?replace=true]` | full JSON list (same rules as the Admin Node: all or nothing) |
| `GET /v1/users` | connected users, with their roles |
| `POST /v1/users/{u}/roles` `{ "role": … }`, `DELETE /v1/users/{u}/roles/{role}` | give / remove a role |
| `POST /v1/users/{u}/move` `{ "channel": n }` | move |
| `GET /v1/roles`, `POST /v1/roles`, `PATCH /v1/roles/{name}`, `DELETE /v1/roles/{name}` | roles (`permissions` visible with `manage_groups`) |
| `POST /v1/tokens` `{ "role": … }` | single-use privilege key |

"Categories" are channels that contain others. Codes: 200/201 success; 400 malformed request; 401 invalid key; 403 insufficient rights; 404 unknown; 409 already exists;
422 value refused by the server (the message explains); 503/504 server unreachable. Commands run **one at a time**. Channel passwords are never returned.

    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" https://127.0.0.1:8443/v1/channels
    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
         -d '{"name":"Pit A","parent":7,"max_users":4,"groups":["commissioner"]}' https://127.0.0.1:8443/v1/channels

*Known limitation*: whisper lists are settings specific to each client, the server does not know them: the API can neither read nor change them (they are shared by export / import, see above).

## Customising: themes and layout

### Layout

- **Left menu collapsed to icons**: "Collapse menu" button at the bottom of the menu (the same button reopens it).
- **Right panel (inspector) can be hidden**: button on the right of the top bar.
- **Resize with the mouse**: drag the edge between the menu and the content, between the channel list and the chat, and between the chat and the inspector. **Double-click**: original size.
  Keyboard: select a splitter (Tab), then left / right arrows (Shift: bigger step). Dragging the menu below 130 px collapses it to icons.

These choices are remembered on the computer.

### Themes

Settings → **Theme**, with instant preview ("Cancel" returns to the saved theme). Four themes are provided: **Riftcom sombre** (original), **Cendre** (soft grey, steel blue), **Indigo** (charcoal, indigo accent) and **Clair** (light). Theme names are not translated.
The status colours (green connected, amber warning, red error) keep their meaning in every theme.

**Create a theme** (a text editor is enough: no tools, no compilation):

1. Settings → **Themes folder** (or, by hand, the `themes` folder next to `settings.json`, in `%APPDATA%\Riftcom`).
2. Create a folder in it (lowercase letters, digits, `-` or `_`; for example `my-theme`) containing:
   - `theme.css` — the colours (use `themes/riftcom-sombre/theme.css`, shipped with the application, as a model);
   - `theme.json` (optional): `{ "name": "My theme", "author": "Me", "scheme": "dark" }` (`scheme`: `dark` or `light`, for native checkboxes, menus and scroll bars).
3. Reopen Settings: the theme appears in the list.

`theme.css` redefines variables in `:root`. A colour is written as **three numbers "R G B"** separated by spaces (`--accent: 88 101 242;`). Any variable not redefined keeps the original theme's value.

| Variable | Purpose |
|---|---|
| `--bg-base`, `--bg-surface`, `--bg-elevated`, `--bg-hover` | background of the page, of panels and bars, of raised elements (fields, cards), hover |
| `--border-subtle`, `--border-strong` | thin / strong borders |
| `--text-1`, `--text-2`, `--text-2b`, `--text-3`, `--text-4`, `--text-5` | text, from strongest to most discreet; `--level-off`: unlit level bar |
| `--accent` | solid buttons; `--accent-soft`: tints (light backgrounds, borders, rings); `--accent-text`, `--accent-text-hi`: accent text; `--on-accent`: text on the accent |
| `--ok`, `--err`, `--warn`, `--violet` (and their `-hi` variant) | text shades of the states (green, red, amber, violet) |
| `--font-sans`, `--font-mono` | fonts |
| `--nav-w`, `--list-w`, `--insp-w` | initial widths of the menu, channel list and inspector |

`theme.css` can also contain any CSS rule to go further (see the last rule of the Indigo theme, which makes the active navigation button solid).

**Security**: a theme is CSS, never code: it can neither run a script nor connect to the Internet. It can, however, change the look of any element:
**only install themes from people you trust**.

## Files to back up

| File | Where | Why |
|---|---|---|
| `identity.key` | `%APPDATA%\Riftcom` (client) | your identity and roles. **Never share it.** To change PC, copy it. |
| `riftcom_server.key` | server data folder | the server's identity: without it, every client sees a **different fingerprint** and identities (roles, bans) are no longer recognised. **Back it up, never share it.** |
| `riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_welcome.json`, `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` | server data folder | channels, roles, who has what, bans, welcome message, server name and images. |
| `riftcom_api_<name>_<…>.key` | server data folder | identity of each API key of the server application (carries its role: secret; deleted when the key is removed). `riftcom_api.key` is the one used by `riftcom-ctl` / standalone `riftcom-api`. |
| `settings.json`, `known_servers.txt`, `volumes.json`, `sounds\`, `soundboard.json`, `soundboard\` | `%APPDATA%\Riftcom` (client) | settings, trusted fingerprints and the volume chosen for each person; your own sounds; soundboard grid and sounds. No password is stored there. |

Uninstalling **never** deletes these folders.

## Security

**What is protected**
- Voice, nicknames and passwords are **encrypted and authenticated** (ChaCha20-Poly1305), with per-session keys and **forward secrecy**: a recording of the traffic stays unreadable even if the server key leaks later.
- **Server impersonation** is detected thanks to the pinned fingerprint; the password is only sent after verification.
- Forged, replayed or unknown-origin packets are ignored. Password attempts: address blocked for 60 seconds after 5 failures. The server never answers invalid packets and its replies are smaller than requests (no amplification).
- No server password is written to the client's settings; those you choose to remember go to the Windows vault. Channel passwords are hashed (PBKDF2-SHA256).

**What is not (yet) protected**
- A network observer can guess *when* someone is speaking and the packet sizes (inherent to variable-bitrate Opus).
- At the very first connection, if the fingerprint is not compared, an active attacker present at that precise moment can step in: **always compare the fingerprint**.
- Private messages are not end-to-end encrypted (see above).
- The Opus decoder is `unsafe-libopus` (the official libopus translated to Rust: same audio stream, nothing to install). A switch to the original libopus is planned before wide distribution.
- The server application keeps the server password **in clear** in `server_settings.json`: protect that folder.

## Versions and updates

- Numbering `0.<milestone>.<fix>`. The **network protocol** has its own number (10 today): a client and a server only understand each other if it is identical.
- Facing another version, the application shows "server too old: update it" or "server newer: update your client" instead of staying silent.
- **Always update the server before the clients.** The client version is shown under the logo (hover: protocol version), the server's in the header.
- To update, click *Update* in the client (from 0.27.0 on) or in the server application (from 0.28.0 on), or run the new installer: your data is not touched.
- **New-version notification**: at launch (at most once an hour), then once a day while it stays open, the client asks GitHub for the latest published version.
  If it is newer, a **banner inside the application** (never a window over your game) offers *Update*, *Skip this version* or *Later*.
  On Windows, *Update* downloads the installer, checks its signature, then closes, installs and restarts the application. If you are connected to a server, nothing is interrupted until you click *Install and restart*. If something fails, the *Download* button opens the release page.
  No information about you is sent, and nothing is installed without you. Settings → *Tell me when a new version is available* to turn it off, or *Check now* to test on demand. The answer opens in a window inside the application.
- **The server application warns too**: a banner at the top of the dashboard (*Update* / *Skip this version* / *Later*). Once the installer is downloaded and verified, it shows **how many people are connected** and waits for your go-ahead before interrupting the server; if nobody is there, it installs right away. The server restarts by itself, then the clients reconnect. Since the server runs for weeks without being opened, it re-checks every hour whether a day has passed since the last call to GitHub. The checkbox is in the dashboard settings and applies immediately, without restarting the server. The command-line server checks nothing.
- Coming from **OpenVox** (the project's former name)? At first launch, Riftcom **copies** (deleting nothing) the identity, settings, known servers and, on the server side, the key, channels, roles and identities: fingerprint and roles are kept.
  The installers uninstall OpenVox. Once everything works, you can delete `%APPDATA%\OpenVox` and `%APPDATA%\OpenVox Server` by hand (first keep `identity.key` and `openvox_server.key`).

## Troubleshooting

- **Nobody can connect to the server**: firewall (Riftcom Server's UDP rule; "Repair rule" button), router port forwarding, correct port entered, correct password. The server log says why a client is refused.
- **"I hear nothing" / "nobody hears me"**: choose the right device in Settings, check that Windows allows the microphone, and that your voice threshold is not too high (the green bar must go past the orange mark).
- **Push-to-talk does not work in a game**: run Riftcom as administrator if the game is.
- **The antivirus flags the server installer** ("Trojan" or similar): this is a *false positive*, common for a new unsigned program that opens the firewall, starts with Windows and has no window. Riftcom uses neither PowerShell nor encoded commands.
  You can report the file to Microsoft (<https://www.microsoft.com/wdsi/filesubmission>, "Software developer") or exclude `%LOCALAPPDATA%\Riftcom Server`. The real solution is code-signing the executable.
- **The remembered password does not work**: the application tells you whether the Windows vault refuses or finds nothing; type the password again.
- **"Different fingerprint"**: the server has changed (reinstalled without its `riftcom_server.key`) or someone is intercepting. Only accept after checking with the administrator; you must type `REPLACE` to confirm.

## Building from source

Requirements (Windows): Rust, Visual Studio C++ build tools, `cargo install tauri-cli --locked` (WebView2 ships with Windows 11).

    cargo test                                        (tests for the whole project)
    cargo build --release -p riftcom-server           (command-line server)
    docker build -t riftcom-server .                  (Docker image of the server)
    cd apps\desktop        && cargo tauri build       (client installer: src-tauri\target\release\bundle\nsis\)
    cd apps\server-desktop && cargo tauri build       (server installer)

Layout: `crates/protocol` (messages, encryption), `crates/server`, `crates/client`, `crates/app` (desktop application engine, no interface), `crates/api` (`riftcom-api`),
`apps/desktop` and `apps/server-desktop` (Tauri 2 applications, web interface in `ui/`). Each application has its own `target` folder.
Adding a built-in theme: create `apps/desktop/ui/themes/<id>/` (same files) and add it to `ui/themes/themes.js`; recompiling `ui/tailwind.css` (`npm run build:css`) is only needed if new Tailwind classes are added.
Network headers and encryption labels deliberately keep the old internal name "OpenVox": changing them would break existing identities.
