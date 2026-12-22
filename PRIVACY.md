# Privacy policy

*Last changed: 22 December 2026. This covers the Kiln app for Windows and the web pages it opens for friends.*

Kiln runs on your own PC. There is no Kiln server and no Kiln account, and the people who make Kiln receive nothing from it: no names, no addresses, no usage data.

## Signing in with Google

Signing in is optional. It lets a server's host be sure who a friend is.

- **What Kiln asks Google for:** your name, your email address, and the number Google uses for your account. Nothing else, such as your contacts, files or mail. Google's answer can also hold a link to your profile picture, which Kiln ignores.
- **Where it goes:** from Google straight to the PC of the host whose page you signed in on. If you are the host, that is your own PC.
- **What it is used for:** recognising you when you come back, showing the host who is asking to be let in, and showing them what you did on their servers.
- **What is kept:** those three things, in one file on the host's PC, with the times you visited and what you did. Kiln doesn't keep the keys Google gives it for signing in.
- **Who else gets it:** nobody. Kiln doesn't sell it, share it, use it for ads or use it to train AI.

Kiln's use of information received from Google APIs follows the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.

## Google Drive backups

This is separate from signing in, and off until you connect it.

- **What Kiln asks Google for:** permission to add files to your Google Drive and to work with the files Kiln added (the `drive.file` permission), plus your email address. Google doesn't let Kiln see anything else in your Drive.
- **What goes there:** copies of your server backups, and a copy of the server's mods, plugins and settings so it can be made again on another PC. Some plugins keep passwords in their settings, and those are copied too. The copies go straight from your PC to your own Google Drive.
- **What is kept on your PC:** your email address, which backups were copied, and the key Google gives Kiln for this, encrypted with your Windows account.
- **How to stop:** press **Disconnect** on the **Cloud backups** page. Kiln deletes its key and tells Google to cancel it. The copies stay in your Drive until you delete them there or in Kiln.

## What Kiln remembers on your PC

Kiln keeps a list of recent events, such as starts, crashes and players joining, and how long each player has played on your servers. Links you joined with are remembered so you can join again. When you open the Join page, Kiln looks at the clipboard once and uses the text only if it is a join link. None of this leaves your PC.

A player's profile is read from your own server's files when you open it, and is not sent anywhere.

## Having it removed

Ask the host to remove you on Kiln's **Friends** page. That deletes your email address, Google's number and your sign-ins from their PC. Your username can stay in their record of recent actions until newer ones replace it. You can also remove Kiln at [myaccount.google.com/connections](https://myaccount.google.com/connections).

Hosts can clear their own details with **Sign out** on the same page.

## World map and problem reports

- **World map:** Kiln draws it on your PC from your world's files and keeps the drawings in its own folder. To show players on the map, it asks your server where they are while you look at it. If Minecraft: Java Edition is installed, Kiln reads block textures from it and changes nothing there. None of this goes online.
- **Problem reports:** **Report a problem** makes a text on your PC and hides links, addresses, passwords, emails, chat and names it recognizes. Read it before you post it, because it can miss something. When you press **Open on GitHub**, your browser opens a filled-in form that carries this text, and it becomes public only when you submit it.

## What else goes online

- To show players' skins, Kiln asks Mojang for them, using the player's public Minecraft account number, and keeps each picture on your PC. Turn off **Show players' skins** in Kiln settings to stop this.
- When you open a server's Plugins or Mods page, Kiln asks Modrinth about newer versions. It sends a fingerprint (SHA-1) of each plugin or mod file, the game version and the kind of server. The files themselves, and anything about you or your world, are not sent.
- Kiln contacts the makers of Minecraft server software, Modrinth, Java's publisher and GitHub to list and download what you ask for, and to look for updates.
- If you turn on a join link or phone control, that traffic passes through Cloudflare.
- If you turn on Discord posts, player names and server events go to the channel you chose.

These services see your internet address, as any website does, and have their own privacy policies.

## Questions

[Open an issue](https://github.com/Akira-official/Kiln/issues), without personal details, or write to the contact address on the Google sign-in screen. Changes to this policy appear in this file, and its history is public.
