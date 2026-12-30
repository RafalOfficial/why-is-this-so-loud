# Privacy

**Nothing leaves your PC, except one question once a week: is there a newer version?** No account, no statistics, no crash reports.

## It listens to your programs. What does that mean?

To play everything at one loudness, the app has to know how loud each program is. Windows gives it two things for that: a level meter, and the sound of one program at a time. The app works out one number from that sound, ten times a second, and throws the sound away. It is never saved, never sent, and never made into text. It doesn't listen to your microphone.

## What it keeps on your PC

You find all of it in `%AppData%\Why Is This So Loud`:

| File | What is in it |
|---|---|
| `settings.json`, with copies named `settings.last`, `.before` and `.broken` | your settings, and up to three older versions of them, so that a damaged file never costs you everything |
| `original-volumes.json`, `sliders.now` | how loud each program was before the app touched it, so everything can be put back |
| `learned.json` | how loud each program usually is, the last loud moments, and the fox's week. For channels and artists it keeps a scrambled number instead of a name. `secret.bin` makes these numbers different on every PC. |
| `headphones.json`, `battery.csv` | the last battery of your headphones, and the history if you switch it on |
| `sound.json`, `app.json`, `restarts.json` | which output was in use before, when it last looked for a new version, and how often it had to start itself again |
| `pictures` | the picture you gave your headphones, if you did |
| `log.txt`, `log.old.txt` | a small log for finding mistakes, without names of songs, windows or people, and with shortened addresses |

Titles of songs and videos are shown in the panel and never written down. While it runs, the app remembers how loud the songs it has heard were, each under a number made from title and artist. That is only in memory, never in a file, and gone when you quit. Delete the folder and all of it is gone. When you remove the app, it asks whether you want that.

## What it hears over Bluetooth

AirPods send a short message about themselves all the time, to anybody near. The app reads the ones that look like yours, for battery, case and ears. It ignores your neighbours' and never keeps their messages.

If you paste the two keys of your AirPods from a Mac, they stay in the settings file and its copies on your PC. They are left out when you save your settings to share them. [More about them](docs/keys-from-a-mac.md).

## When it goes online

Once a week it asks GitHub for the newest version. GitHub sees your internet address then, as with any page you open. Nothing about you or your PC is sent along. You can switch it off under **About**, and then the app never goes online at all. A new version is only downloaded after you said yes.

## The report

Under **Checks** you can save a report for asking somebody for help. It's a text file on your PC. Read it, and decide yourself who gets it.
