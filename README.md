# Aniimo Outings

An [aLogs](https://github.com/AniiLogs/aLogs) plug-in that records what your Aniimo bring back from their Outings (the
camping trips sent from an RV Park) and sends it to [AniiLogs](https://aniilogs.app), so the drops can be charted per
place and trip. The drops are decided by the game's server; the only place to see them is the game's **Trip Rewards**
screen, so that is what this reads.

## What it does

- It only runs inside aLogs, while the game runs and its switch is on (on its row in General Settings › Plug-ins; it
  has no sidebar entry). It has no window. Over the game it shows a
  notice when it reads a trip and when it has sent it (the place, the trip and how many rewards), or why one couldn't
  be sent; aLogs' own Notifications settings turn them off. Its Details (General Settings › Plug-ins,
  `page/settings.html`) hold its live state (running, screen, last trip, sent) and what it sends. aLogs doesn't show `page/index.html` for it (it is settings-only there).
- About once a second it looks at a thin band of the game's picture, from aLogs' shared capture, where the Trip Rewards
  screen has its **Confirm** and **Send Again** buttons. When they are there it reads the whole screen:
  - the title and the place ("RV Park: Sea of Flowers") and the trip ("Camping: 20h 0m"), with Windows' own OCR;
  - each row: the Aniimo's portrait (a 16 x 16 fingerprint of it) and how many skill badges it has;
  - each reward card: its colour (the item's quality), a 16 x 16 fingerprint of its picture, and its count.
- Once two looks a third of a second apart agree, it sends that once. The same screen isn't sent again while it stays up, even if a
  later look reads a count differently (the place, the trip's name and the card colours make it the same screen).

## What it reads, writes and sends

- **Reads:** aLogs' shared capture (`Local\aLogs.Capture.v2`) and, while aLogs shares it (General Settings › Account ›
  "Read the game's saved data on this PC", on by default), aLogs' copy of the game's saved outing rewards (`%LOCALAPPDATA%\aLogs\meter\game-saved.json`: each reward's total from
  the last trip that brought it, no UID). Never the game's memory, files, registry or network traffic.
- **Writes**, in its own data folder (`%LOCALAPPDATA%\aLogs\plugin-data\aniimo-outings\`): `hosted\status.json` (its state
  and last trip), `outings.log` (places, trips and counts it saw and sent; never a name), and `pending\` (screens waiting to be
  sent while offline; at most 200).
- **Sends** to `https://aniilogs.app/api/outings`, with no sign-in, a few seconds after the screen is read (once the game has saved all its numbers for the trip, usually under 10 s, 20 s at most; the screen may stay up or be closed): the record above (with the
  game's saved reward numbers, which changed since before the screen and whether all had come, when aLogs shares them, to check the counts read) and a JPEG of the Trip Rewards
  screen with everything that isn't the screen's own blacked out (the world behind, name tags, other windows). Never the
  player's name, UID or Discord sign-in. The site keeps a salted hash of the sender's network address only, for its rate
  limit and to keep a trip sent twice once.
- The site publishes everyone's trips at `https://aniilogs.app/api/outings.json` and `.csv`: places, trips, Aniimo and
  rewards only, with no picture and nothing that tells who sent them. The pictures are kept for checking only.
- The site names the items, Aniimo, place and trip by matching the fingerprints against a reference made from the game's
  own icons and tables. That reference is not in this repository.

## Building

```powershell
cargo build --release
```

The program is `target\release\aniimo-outings.exe`. aLogs' shared crates (`alogs-pil`, `alogs-capture`) come from
github.com/AniiLogs/aLogs, pinned to one commit in `Cargo.toml`.

Try it on a saved screen (a PNG of the whole game window):

```powershell
.\target\release\aniimo-outings.exe --read screen.png
```

`--send screen.png` also sends it; `ALOGS_OUTINGS_URL` points it at another address (a local copy of the site's API).

Tests: `cargo test`. The tests on real screens need `OUTINGS_SHOTS` (a folder with `ex1.png`); players' pictures are
never committed.

## Trying it in aLogs

Put a folder with `plugin.json`, `aniimo-outings.exe` and `page\` in `%LOCALAPPDATA%\aLogs\plugins-dev\aniimo-outings\`
and start aLogs with `--dev-plugins` (see aLogs' docs/plugin-makers.md). Developer mode sends no leaderboard runs.

## Releases

`.github/workflows/build.yml` builds the zip on every PR and push, and on `main` publishes release `v<version>` when
`plugin.json`'s version has none yet. Each version needs its patch notes in `CHANGELOG.md`, or the build fails. aLogs installs a release only once AniiLogs has put the plug-in on its signed
approved list. It is one of aLogs' default plug-ins: the installer carries its newest approved release, on unless the
player switches it off, and General Settings › Plug-ins offers each newer one.

MIT licence.
