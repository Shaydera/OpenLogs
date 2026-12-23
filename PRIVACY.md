# Privacy

OpenLogs analyses World of Warcraft combat logs on your own device. There is no account, no upload, no cookies, no analytics and no tracking.

The website [openlogs.gg](https://openlogs.gg) and the web app at [app.openlogs.gg](https://app.openlogs.gg) are covered by their [privacy notice](https://openlogs.gg/privacy.html). This page covers the desktop app and builds you make yourself. Questions go to privacy@openlogs.gg.

## Desktop app

**Your combat logs.** The app reads a log directly from your disk and analyses it on your device. The log is never sent anywhere. Logs contain the character names of everyone in your group; they stay on your device as well.

**What is stored on your device.** The app keeps the same data as the web app, in its own browser storage:

| What | Kept until |
|---|---|
| Settings: theme, UI size, report and replay options, saved time ranges, the update check and the version of the last update notice you closed | You change or delete them |
| The index of each opened log, so it opens again without being read twice; it contains the character names from that log | The 20 most recently used are kept, older ones are removed |
| The recent list: file name, size, zone, start time, number of pulls and when you opened it, and a handle that lets the app reopen the file | The 12 most recent are kept |

None of it leaves your device. Removing a log from the recent list deletes its entry and its index. A log whose file the app no longer finds leaves the recent list, and its index is removed once it is no longer among the 20 most recently used. The same goes for the old index of a log that changed on disk and got a new one when you opened it again. To delete everything, delete the folder `%LOCALAPPDATA%\gg.openlogs.desktop` and, if it exists, `%APPDATA%\gg.openlogs.desktop`, which earlier versions used.

**Update check.** Unless you turn it off in the settings under Updates, the desktop app asks the GitHub API (`api.github.com`, GitHub, Inc., USA) for the list of OpenLogs releases when it starts and every 30 minutes while it runs, to tell you about a newer version. GitHub receives the usual request data: your IP address, the time and browser details such as the user agent. See [GitHub's privacy statement](https://github.com/site/privacy). The app does not update itself; a notice links to the release page, which opens in your browser.

All game data, spell, class and boss images and map art included, ships with the app, and OpenLogs sends no other requests itself. It runs in Microsoft's WebView2 runtime, which can contact Microsoft on its own, for example for SmartScreen checks and its own updates; see the [Microsoft privacy statement](https://www.microsoft.com/privacy/privacystatement). Installers are downloaded from GitHub; see [GitHub's privacy statement](https://github.com/site/privacy).

## Your own builds

Builds serve the game images themselves, like the desktop app; `npm --prefix ui run build:web` also links the privacy notice given in `VITE_PRIVACY_URL` at build time. The dev server loads the images from `wow.zamimg.com`, the image server of Wowhead (ZAM Network LLC, USA), which receives your IP address, the time, the image requested and browser details such as the user agent; see the [Wowhead privacy policy](https://www.wowhead.com/privacy). If you host a build for others, you are responsible for its privacy notice.

Last updated: 23 December 2026
