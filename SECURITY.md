# Security policy

## Reporting a problem

Please report security problems privately, not in a public issue: [report a vulnerability](https://github.com/Akira-official/Kiln/security/advisories/new). Only the maintainer sees it. Say what you did, what happened and which version you use. Please give us a fair chance to fix it before you tell others.

Kiln is made by a small project. There is no bounty, and we can't promise a reply time, but security comes before new features.

## Which versions get fixes

Only the newest. Kiln updates itself unless that is turned off.

## How Kiln protects you

- **Updates** are checked against a key built into the app. One that isn't signed by the publisher is thrown away.
- **Friends** can do only what their role allows, on the servers they were given. Removing someone works at once. Nobody can become the owner by signing in.
- **Google sign-in** happens on Google's own page, so Kiln never sees a password. Kiln drops Google's keys straight after learning who someone is.
- **Google Drive** access covers only files Kiln made there. Friends and phones can't reach it, and every copy is checked after it arrives and before it is restored.
- **Secrets** such as Discord webhooks, tunnel tokens and the Google Drive key are encrypted with your Windows account.
- **Mods for friends** are looked up on Modrinth by the friend's own Kiln. A host can't send a program.
- **Java** keeps itself up to date.

## Good to know

- A personal link or a phone link works like a password. If one gets out, press **New link**.
- A **Manager** can run any server command. Give that role only to people you fully trust.
- Mods and plugins are programs made by others, and run with your Windows account's rights. Kiln doesn't check what they do.
- The Google client in official builds can be read from the app, as in any desktop app. It identifies Kiln and gives no access to anyone's account.
