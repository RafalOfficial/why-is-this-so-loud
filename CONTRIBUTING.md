# Helping

Thank you! The most useful things, in this order:

1. **Say what went wrong.** Settings, **Checks**, **Save a report**, and attach the file to an [issue](https://github.com/RafalOfficial/why-is-this-so-loud/issues). It has no names, addresses or titles in it, and you can read it first.
2. **Translate.** [assets/words](assets/words) has one file per language, one line per sentence: `English text = your text`. Copy `pl.txt`, keep the `{}`, and add your file to the list in [crates/base/src/words.rs](crates/base/src/words.rs). What is missing stays English. No programming needed, a [new issue](https://github.com/RafalOfficial/why-is-this-so-loud/issues/new) with the file attached is enough.
3. **Tell us about your headphones.** Which model, does the card come, does the battery fit?
4. **Fix something.** For anything bigger than a small fix, please open an issue first, so nobody works for nothing.

## Rules that never change

- Nothing goes louder because of the app. When in doubt, quieter.
- Every slider goes back to where the person had it: after quitting, after a crash, and for programs that aren't running.
- No driver, no administrator rights, nothing injected into other programs, never more than a program's name and maker from Windows.
- Nothing leaves the PC except the question whether there is a new version.
- Nothing pops up over a game or a film, and notes make no sound.
- Texts are short and in plain words. If a friend who never opens settings doesn't understand it, it isn't finished.

## Working on the code

You need [Rust](https://rustup.rs) and Windows 10 or 11. The [table in the README](README.md#build-it-yourself) says which folder does what.

```sh
cargo test --workspace
cargo run -p why-is-this-so-loud
```

The tests make no sound and touch neither your sliders nor your settings. Some look for a virtual output called "Steam Streaming Speakers" and skip themselves if there is none.

Taking code from another project? Only if its licence allows it in an MIT program, and with its notice in [tools/licences](tools/licences). Code under the GPL can't come in, not even a little.
