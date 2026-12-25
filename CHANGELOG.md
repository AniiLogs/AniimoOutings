# Aniimo Outings: patch notes

Each `## x.y.z` section is that version's patch notes: aLogs shows them (General Settings › Plug-ins › Patch notes), and
the build puts them on the GitHub release. Write for players: what is different for them, not how it was done. Newest
first; group under **New**, **Improved** and **Fixed**. The build fails when plugin.json's version has no section.

## 0.1.5

### Improved
- **Its Details follow your aLogs theme,** light themes too.
- **The check against the game's own totals is more reliable:** it now waits until the game has saved all of them. A trip is
  sent a few seconds later than before, still by itself. You can close the screen as soon as the notice says it was read.

## 0.1.4

### Improved
- **A trip is sent as soon as it's read:** you no longer have to close the Trip Rewards screen first.
- **A notice when your trip has been read,** and another when it's sent. The separate switch for these notices is gone.

## 0.1.3

### New
- **Details in General Settings › Plug-ins** now shows whether it's running, your last trip, and exactly what is sent and where.

## 0.1.2

### Improved
- **Your rewards are checked against the reward totals the game saves on your PC,** so a misread number can be caught.

## 0.1.1

### New
- **A notice over the game** when a trip is sent, or when it couldn't be.

### Fixed
- **Each trip is sent only once.** The same Trip Rewards screen could be sent twice.

## 0.1.0

The first version: reads the Trip Rewards screen once per trip and sends it to AniiLogs, for the drop charts.
