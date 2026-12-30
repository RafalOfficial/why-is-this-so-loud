# Exact battery, with two keys from a Mac

You don't need this, the app works without it. But if your AirPods are also paired with a Mac, that Mac knows two keys that help:

| Field in the app | Its name on the Mac | What you get |
|---|---|---|
| Key that says who they are | `MagicAccIRK` | Your AirPods are recognised for certain, even when somebody next to you has the same ones |
| Key for the battery | `MagicAccEncKey` | The battery to 1 %, instead of steps of ten |

Each one also works alone.

> **We haven't tried the steps on a Mac ourselves.** They come from the [guide of CAPod](https://github.com/d4rken-org/capod/blob/main/docs/airpod-keys.md), an Android app that uses the same keys. Reading the messages with the keys is tested with a published example, not with AirPods of our own.

## Get them from the Mac

You need the Mac's password, and macOS 12 Monterey or newer. [Older ones don't show these entries](https://github.com/d4rken-org/capod/issues/356).

1. Hold the **Option** key and click the Bluetooth symbol at the top of the screen. Under your AirPods is their address, something like `A1:B2:C3:D4:E5:F6`. Write it down.
2. Press **Cmd + Space**, type `Keychain Access` and press Return ([Apple's help](https://support.apple.com/guide/keychain-access/kychn001)). If the Mac offers the Passwords app instead, stay with Keychain Access.
3. Search for `MobileBluetooth`. If nothing is found, click **System** on the left first.
4. Open the entry whose **Account** is the address from step 1. There can be several.
5. Tick **Show password** and type the Mac's password. It may ask more than once.
6. A longer text appears. Find these two places and copy what stands between `<string>` and `</string>`. Leave the rest alone, the app doesn't need it.

```xml
<key>MagicAccIRK</key>
<string>00-11-22-33-44-55-66-77-88-99-AA-BB-CC-DD-EE-FF</string>
<key>MagicAccEncKey</key>
<string>FF-EE-DD-CC-BB-AA-99-88-77-66-55-44-33-22-11-00</string>
```

## Put them into the app

Open the settings, **Headphones**, your AirPods, **Exact battery, with keys from a Mac**, and paste each key into its field. A key has 32 digits and letters from a to f. Dashes, spaces or colons between them don't matter.

A few seconds after your AirPods are heard, the battery goes in steps of 1 %. If it doesn't, it's the wrong key. Nothing breaks then, the app goes on as before.

The keys [stay the same](https://github.com/d4rken-org/capod/blob/main/docs/airpod-keys.md) whichever phone or computer you use. After a reset of the AirPods you may need new ones.

## Where the keys go

Nowhere. They stay on this PC, as readable text in `%APPDATA%\Why Is This So Loud\settings.json`. The app never sends them, and the report for finding faults only says that there are keys.

When you save your settings to a file, the keys stay out of it, so you can give that file to somebody.

## What could somebody do with them?

Keep them to yourself, but don't lose sleep over them. They only belong to the short messages that AirPods send to everybody around them.

- **Could:** notice that your AirPods are nearby. They change their address all the time so that nobody can, and [this key undoes that](https://github.com/stuffz/airpods/blob/HEAD/docs/ble.md). Read their exact battery. Perhaps imitate their messages, so that an app shows something wrong.
- **Couldn't, as far as is known:** connect to them, listen to you, play something, change a setting, or find them from far away.

## No Mac?

On Linux a small script gets the keys, it's in CAPod's guide. On Windows we know no simple way. [MagicPods](https://magicpods.app/blog/post-16/) lists copying both keys among its features, as far as we can tell only together with its own driver.
