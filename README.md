# Why Is This So Loud?

You pick how loud your PC may get, once. No game, video or song goes past it, nothing blasts your ears, and your AirPods finally behave on Windows.

![You pick your limit. A video, a scream and an explosion get too loud, and a fox keeps each of them down. He takes an AirPod out, and the music pauses.](docs/clip.webp)

Free, open source, for Windows 11 and 10. No account, no ads, no driver, no administrator rights. It lives by the clock, needs about 10 MB of memory and about 1 % of one processor core while music plays, and a desert fox does the work.

## Download

[**Why-Is-This-So-Loud-setup.exe**](https://github.com/RafalOfficial/why-is-this-so-loud/releases/latest/download/Why-Is-This-So-Loud-setup.exe), about 3 MB. Start it, pick your limit by ear, done.

No setup? Take [the program alone](https://github.com/RafalOfficial/why-is-this-so-loud/releases/latest/download/Why-Is-This-So-Loud.exe): one file, runs from anywhere.

Windows may say ["Windows protected your PC"](#windows-protected-your-pc). Here is why.

## One limit

Say you pick 70 dB, and Windows' volume stands at 100 %:

| | Without the fox | With him |
|---|---|---|
| A quiet video | 65 dB | 65 dB |
| A loud game | 80 dB | **70 dB** |
| The next video, much louder | 80 dB | **70 dB** |

- **Windows' volume is yours.** Leave it at 100 % if you like. The higher it stands, the better quiet things keep up, and nothing goes past your limit. Turn it down, and everything gets quieter, as always.
- **Every program on its own.** The fox learns how loud each one really is and turns down only the loud ones, a new video in the same browser, too.
- **Nothing blasts.** Sudden peaks are cut in about a hundredth of a second. New programs, and programs that were silent, stay low until their first sound proves harmless.
- **Careful with headphones.** You can't pick more than about 85 dB there, unless you change that yourself. It also holds for programs you told him to leave alone.
- **Every song at your limit,** whatever played before, and it keeps most of its own quiet and loud parts. You'd rather have every part equally loud, or all the ups and downs? Pick it in the settings. Only what is extremely loud by itself, like hardstyle, ends a bit lower when your limit is above 75 dB: it would still sound like shouting.
- **Games keep their moments.** Footsteps stay quiet and shots stay loud, only what hurts is cut.
- **"What was that?"** A list of the last loud moments: which program, when, and how loud it would have been.
- **Click "No fox"** in the panel to hear four seconds without him.
- **Your hand wins.** Make one program louder or quieter than the rest, or tell him to leave it alone.
- And: hush everything with a key you pick, quieter and calmer at night, also in films, a sleep timer, a game that goes down while a friend talks, music that is learned per artist and channel.

![The panel by the clock, in the desert by day and by night](docs/panel.webp)

## AirPods that behave

- **Open the case, and a card pops up:** battery of both buds and the case, and one button to connect. It works out which pair is yours, so your neighbour's stays quiet.
- **Take a bud out, and it pauses. Put it back, and it goes on.** Music and videos, and only what it paused itself. Games have no pause button for anybody else. On the newest AirPods only one of the two buds can be heard, see [below](#what-it-cant-do).
- **Your microphone stays yours.** Windows likes to switch to the AirPods' microphone, and then everything sounds like a phone call. The fox puts yours back, and tells you which program did it.
- **It says why the sound dropped:** empty battery, a program on the microphone, a weak signal. And there is a **Fix sound** button.
- **Moved to your iPhone?** One click brings them back.
- **Sound follows them,** keeps to your limit however loud Windows had them last time, and goes back to your speakers afterwards.
- **No swallowed first second,** and no more waiting for them to connect: press play, and they come over, if your phone is quiet. Both are switches.

It works with AirPods and Beats. Other Bluetooth headphones can connect, keep to your limit, show the battery that Windows knows, and pause your music when they disconnect. I can only try it with AirPods Pro 3, so [tell me](https://github.com/RafalOfficial/why-is-this-so-loud/issues) how yours do.

![The card for the case, small notes, and the settings](docs/cards.webp)

## Let him out

Switch on **Let him out**, and the fox leaves the panel. He stands on your taskbar, or you carry him anywhere on any screen, where he floats on his carpet with your limit above his ears. Move the mouse to him, and there are two buttons for louder and quieter, and the batteries. He nods to the music, sleeps when it's quiet, stomps when something blasts, and likes to be stroked. A click on him opens the panel.

![The fox asleep on the taskbar of one screen, and on his carpet on the other, with your limit above him and the batteries below](docs/pet.webp)

## What it can't do

- **It can't measure your ears.** Every number of decibels here is an estimate and can be off by 10. That's why it says "about", and why it asks you once to match a voice across the table.
- **It only turns down.** Windows has no slider above 100 %. If something is too quiet, turn Windows' volume up: the loud ones stay at your limit.
- **Your limit is what a program sounds like, not every single beat.** A drum or a shot stands out for an instant, as it should. What stands out too far is cut in about a hundredth of a second.
- **It can't hear what comes next.** When something far louder starts right in the middle of something quiet, it takes up to about a tenth of a second until it's down at your limit.
- **A song that swells** from a quiet verse into a loud chorus is a little above your limit for a second or two. And when songs run into each other without a gap or a title, as in a mix, a much quieter one needs up to ten seconds until it's at your limit.
- **Bluetooth headphones are a moment behind.** A bit of sound is always on its way to them already. When you turn Windows up a lot in one go, that bit still comes through louder.
- **Tabs of a browser share one slider.** The fox learns quickly when a new video starts, but two tabs at once are one program for Windows.
- **Programs in "exclusive mode"** go past every slider, and so past your limit. There aren't many, some music players and older games, and it tells you. Turn Windows' volume down for those.
- **No noise control.** Switching noise cancelling needs a driver that takes over your PC's Bluetooth, and an administrator to install it. This app stays without both. Your AirPods' own stem still switches it.
- **On AirPods Pro 3, only one of the two buds pauses the music by itself,** one to three seconds after you take it out. The other one, out or back in, is usually noticed only when the music stops or starts, because the AirPods don't tell a PC any sooner. People report the same for AirPods 4, 5 and Pro 2, and I know of no app without a driver that does better.

## Is it all right with games?

It never touches a game. It moves the same slider you find in Windows' own volume mixer, listens to the sound as a recording program does, and asks Windows for nothing more than the program's name and maker. No driver, nothing injected. No maker of anti-cheat software has promised anything about any such tool, though, and neither can I.

## Does it listen to me?

It listens to your programs, not to you: it works out how loud each one is, and throws the sound away. No sound is saved, nothing is sent, and your microphone stays shut. What it keeps are numbers: how loud each program usually is, and the last loud moments. [More about privacy.](PRIVACY.md)

## "Windows protected your PC"

New programs from people Windows doesn't know get this blue warning. Signing costs money every year, and this app is free. Click **More info**, then **Run anyway**. (On some new PCs "Smart App Control" blocks every program it doesn't know, without such a button. Then this app can't run there for now.) If you'd rather not trust me, [build it yourself](#build-it-yourself): it's one command.

## Getting rid of it

Windows' settings, **Apps**, **Why Is This So Loud?**, **Uninstall**. Every program gets its own volume back, also those that aren't running. Windows' own volume goes down with it, so that nothing is suddenly loud; turn it up again as you like. Nothing of the app stays on your PC unless you want to keep your settings.

Used the single file? Run it once with `--clean`, or with `--clean --data` if your settings should go too, and delete it.

## Questions

**Everything is quieter now!** Only what was louder than your limit. Turn Windows' volume up: the loud things stay where they are, the quiet ones come up. Or pick a higher limit.

**My friends hear my shared game or video too quietly.** Whoever records one program, such as OBS or a shared screen in Discord, gets its sound after the fox has turned it down. Turn Windows' volume down and pick your limit again: for you nothing changes, for them it gets louder.

**One program stayed too quiet after I quit.** Every program gets its own volume back. But when a call program such as Discord turns the others down at that very moment, Windows can keep the lower value for one of them. Turn it up in Windows' volume mixer. In Discord it can't happen once *Attenuation*, under Voice & Video, is at 0 %.

**Windows' "Loudness Equalization" is on.** Switch one of them off, they work against each other.

**Dolby Atmos or Windows Sonic is on.** Some games hide how loud they are then. The app tells you.

**Can I control it from a Stream Deck or a script?** `why-is-this-so-loud.exe --loudness 70`, `--hush`, `--connect`, `--status` and more. `--help` shows all of them.

**Windows 10?** It is made for version 2004 and later, but I could only try it on Windows 11. Please tell me if something doesn't work.

**My language?** The app speaks the language of your Windows, if it knows it: English, Polish, German, French, Spanish, Portuguese, Italian, Dutch, Czech, Turkish, Ukrainian, Russian, Japanese, Korean and Chinese. All but English and Polish were translated by a machine. [Sounds odd in yours?](assets/words) It's a list of sentences, no programming.

## Build it yourself

You need [Rust](https://rustup.rs).

```sh
git clone https://github.com/RafalOfficial/why-is-this-so-loud
cd why-is-this-so-loud
cargo run --release -p why-is-this-so-loud
```

| Folder | What it does |
|---|---|
| [crates/loud](crates/loud) | How loud is each program, and where does its slider belong. The blast guard. |
| [crates/pods](crates/pods) | Hears AirPods, and works out which ones are yours. |
| [crates/sound](crates/sound) | Outputs, microphones, connecting, Fix sound. |
| [crates/media](crates/media) | Pauses players, plays the three clips of the first run. |
| [crates/app](crates/app) | Puts it together: icon, shortcuts, rules, updates. |
| [crates/face](crates/face) | Everything you see, and the fox. |
| [crates/kit](crates/kit) | The small toolkit that draws it, without the graphics card. |

## Licence

[MIT](LICENSE). The typefaces and libraries in it are [other people's work](THIRD-PARTY.md).

Others found out first how these things work, and wrote it down: [furiousMAC/continuity](https://github.com/furiousMAC/continuity) and the people behind CAPod, LibrePods, PodPC and Earlo what AirPods tell the air, [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) how Windows keeps an output for each program. Thank you.

It works with AirPods and Beats, and is neither made nor approved by Apple.
