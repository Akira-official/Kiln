# Changes

## 0.6.0

- Player profiles: click a player to see their skin, health, everything they carry and wear, their ender chest, what they have mined, made and killed, and their latest advancements. Works while they are away too
- Quick actions: give any item from a searchable list with pictures, hand out a kit, heal, feed, move, message or change the game mode of a player, without typing a command
- Set the time and weather, and switch rules such as keeping items on death, from the Players tab
- Move a player to the start of the world, to another player, to where they last died, or to any place
- Make a copy of a server to try things on. It gets its own port, its links and posts start switched off, and the real server is only read. Take the world along or start with a fresh one
- Players' real faces in lists and on the map. You can turn skins off in Kiln settings
- Fixed: on Minecraft 26.4 without Paper, Kiln missed players joining and leaving, and did not notice when the world had been saved, because the game words those lines in a new way. Problem reports now hide chat written that way too
- Update plugins and mods: Kiln finds newer versions, also for files you added yourself, and updates one or all of them. If anything goes wrong nothing is changed, and Undo brings the old versions back, even after a restart
- If the server is on, Kiln offers to stop it, update, and start it again
- Read about a plugin or mod before adding it: pictures, description, links, and every version that fits, so you can pick an older one
- Browse by type, such as Performance, World or Magic, and sort by popular, newest or recently updated
- Kiln warns you before you turn off or remove something others need, and offers to turn those off too
- A plugin or mod that is missing something says so, with a button to find it
- Keep one on the version it has, and find one in a long list
- A needed library that was turned off is turned on again when you add something that uses it
- Easier to read: small text in the light theme, and names on the New server page
- Tabs in a small window fade at the edge, so you can see there are more

## 0.5.1

- Fixed the map staying blank for Minecraft 26.4 worlds, which are saved in a new way
- Fill in around the start: one button has Minecraft make about 500 by 500 blocks of land around the start point, so a new world's map is not empty
- Make more land: grow the map from 500 up to 4,000 blocks across, around any place you right-click, or let it keep going until you stop it
- Textures are crisp up close, the way the game shows them
- The map costs nothing until you open it, and gives its memory back when you close it
- New land shows up within about a minute while players explore with the map open, and a brand-new world says why it is mostly empty
- A new server no longer shows land from a deleted one with the same name
- The 3D map now follows Minecraft's own block recipes, so stairs, fences, doors, rails, crops, chests, beds, signs, banners and heads have their proper shape, picture and direction
- Fences, torches and crops cast shadows, and far-away land matches the colours close up
- Worlds from every age of Minecraft look the same on the map, including 1.12 and older and worlds saved in the LZ4 format
- Finds worlds kept in a separate folder set in bukkit.yml
- Uses the most complete Minecraft on your PC for its textures, not just the newest file

## 0.5.0

- World map: every Java server's world from above, with players, last-seen places, spawn and your own marks. No plugin needed, and it works with the server off
- 3D view: zoom into the map for real sunlight, shadows and water. Follow a player, fly around, change the time of day, show chunk borders and save pictures
- Uses the block textures of the Minecraft already on your PC, or Kiln's own look when there is none
- Report a problem: fills in the details, hides links, addresses, passwords, emails, chat and names, and sends nothing until you post it yourself
- Fixed right-click menus that could close as soon as they opened
- New look: light, dark, black and Match Windows themes, your own accent colour, and a see-through side on Windows 11
- Every page redesigned to use the whole window: a home page with your main server, recent events, backups and this PC's memory
- Smoother movement throughout, with text size, spacing and less-motion settings
- Google Drive backups: copies new backups by itself, checks them, and brings a whole server back on a new PC
- Ctrl+K search, right-click menus, dragging to reorder, and dropping mods and worlds on the window
- Undo for deleted servers, files, backups, mods and bans
- A faster console with search, filters, colours and command suggestions
- Live graphs of memory, processor and players
- Windows notifications for crashes, joins and backups
- A step-by-step guide for your first server
- Play time and last visit for each player
- Join page: remembers servers you joined and spots a link you just copied

## 0.4.0

- Friends: give each friend their own way in and a role (Player, Helper, Manager or custom), per server
- Google sign-in for friends, with no Kiln account server: Google confirms who they are straight to your PC. It appears only in copies built with a Google client
- A record of what each friend did
- One link sets up friends' Minecraft: right version, loader and mods, from Modrinth
- Join links open as a web page that explains how to join, and offers the mods as a pack for other launchers
- Java updates itself every day, which closes the CVE-2026-114938 hole in older releases

## 0.3.0

- Crash doctor: says why a server crashed in plain words and offers a fix with one click
- Every fix can be undone, and the world is backed up before a mod is turned off
- Servers that give up while starting are now noticed, even when they claim all is well
- The cause of a crash also shows on your phone and in Discord

## 0.2.0

The first public version.

- 31 server types, and Modrinth modpacks
- Join links through Cloudflare, free or with your own domain
- Bedrock and Java together, with one switch
- Phone control by link or code
- Discord posts for joins, crashes and the join link
- Backups, schedules, a file editor, and plugin and mod search
- Signed automatic updates
