# cmf-watch

Customising a CMF Watch 3 Pro (board `jx402_08`, stock `1.0.1.77`), emulator first. Only `flash/deploy.py`, `photo/send.py` and
`terminal/client.py` can talk to a real watch, when told to.

## Setup

Two upstream projects are needed; this repo drives them but does not vendor them.

    git clone https://github.com/fmctools/cmf-watch-sdk.git   ~/Documents/External/cmf-watch-sdk
    git clone https://github.com/fmctools/cmf-watch-utils.git ~/Documents/External/cmf-watch-utils

The SDK is the Rust firmware/app toolchain (built here with the distribution's rustc, lld and LLDB); `cmf-watch-utils`
is the emulator and OTA tooling. Point `bin/sdk-env` at a working copy of the SDK as `local/sdk`
(e.g. a symlink or clone), and keep `cmf-watch-utils` at the path above or in `CMF_WATCH_UTILS`. Everything under
`local/` is yours to create and is git-ignored. Further hardware and ABI notes live in the SDK's `docs/`; two
community references are `github.com/jimhooker/cmf-watch3-port-notes` and
`github.com/chrispetrou/cmf-watch3pro-languages`.

- `bin/emu`: boots stock in a window. `APP=app.bin` boots a patched firmware, `FIXTURES=dir` picks the virtual flash;
  `--headless --seconds 30` saves `frame.ppm` instead of opening a window.
- `bin/sdk-env CMD`: runs a build in `local/sdk` (cmf-watch-sdk) with the distribution's rustc, lld and LLDB, e.g.
  `bin/sdk-env scripts/build-fw fmc`, `bin/sdk-env scripts/build-app gallery 1`.
- `bin/prepare DIR LOADER [APP|NAME=FILE...]`: virtual flash with packages and app files installed.
- `patches/`: changes to cmf-watch-sdk, already applied in `local/sdk`. `wp3-files-and-memory.patch` sets up the
  loader's files and memory arenas on the Watch 3 Pro.
- `radio/controller.py PORT`: virtual Bluetooth controller. The watch joins with `bin/emu --hci-port PORT`, senders with
  `--hci-port PORT`. `radio/pair.py` pairs a made-up phone with the emulated watch once per boot; tap Yes
  on the watch.
- `radio/bonding.py`: a central that pairs with the emulated watch, with or without comparing numbers. `radio/cipher.py`
  has the cryptography, checked against the specification's examples.
- `radio/bridge.py`: the emulated watch over plain TCP, for the live tests of the phone app (`WatchLinkTest` in
  custom-claude, which sends photos and installs apps: `WATCH_BRIDGE` is the port, `WATCH_PHOTO` and `WATCH_PACKAGE` files).
- `photo/send.py`: shrinks photos to JPEG of a million pixels and sends them to the open gallery; `--list`, `--delete ID`.
- `terminal/`: a small terminal of our own. `app/` runs on the watch: `fetch` on opening, a log, commands picked by a tap, and the same
  commands from a computer with `client.py`. Changing a setting waits for a yes on the watch. `trial.py` checks it in
  the emulator.
- `dino/`: the Chrome dinosaur, played with the crown: up jumps (a quicker flick jumps higher), down ducks or cuts a jump
  short, a tap jumps too. `app/core` has the rules and the drawing without the watch; `cargo run --example preview DIR`
  there saves a few frames.
- `chat/`: Claude on the watch. `app/` (built as `claude`) shows the last answer of the phone's latest session and sends replies, typed
  or picked with the crown; the phone's side is `WatchChat.kt` in custom-claude. The keyboard has nine buttons for Russian and
  English, letter by letter or T9; a held letter key spells a word that the dictionary lacks. `dictionary/build.py` makes the
  dictionaries from word lists and notes, `dictionary/groups.py` compares ways to put letters on buttons, `app/font.py` makes the fonts.
  `trial.py` runs both sides against each other in the emulator.
- `update/rehearse.py`: a firmware package over virtual Bluetooth into the emulated watch, whole, cut short, damaged, or
  from the QR code screen. The install after the transfer is cmf-watch-utils' model, not the watch's bootloader.
- `flash/deploy.py`: installs the loader and apps over Bluetooth, on the emulated or, with `--watch`, the real watch, without
  a new pairing.
- `drive/walk.py`: scripted input and snapshots; `drive/sheet.py` joins them.
- `bin/gdb`: the gdb batch commands that cmf-watch-utils and cmf-watch-sdk use, on top of LLDB. Commands outside
  the subset are errors.
- `local/` (ignored): emulator runtime, library sysroot, SDK working copy, virtual flash, runs.

The gallery on patched firmware:

    APP=$PWD/local/sdk/target/app-wp3.bin FIXTURES=$PWD/local/apps bin/emu

Sending a photo to it, with the gallery open (the emulator forgets everything when it closes):

    python3 radio/controller.py 33770 &
    APP=$PWD/local/sdk/target/app-wp3.bin FIXTURES=$PWD/local/apps bin/emu --hci-port 33770
    bin/sdk-env uv run --locked python $PWD/radio/pair.py 33770
    bin/sdk-env uv run --locked python $PWD/photo/send.py --hci-port 33770 /path/to/photo.jpg

The terminal builds inside the SDK, through a link and the `members` of `local/sdk/sdk/Cargo.toml`
(`"examples/terminal"`):

    ln -s ../../../../terminal/app local/sdk/sdk/examples/terminal
    bin/sdk-env scripts/build-app terminal 1
    bin/prepare local/terminal-flash local/sdk/target/loader-wp3.wp2app local/sdk/target/terminal.wp2app

The dinosaur builds the same way, with `dino` instead of `terminal`.

The chat, with `claude` as the link's name for `chat/app`, and its trial (about a minute):

    bin/sdk-env scripts/build-app claude 1
    bin/prepare local/chat-flash local/sdk/target/loader-wp3.wp2app local/sdk/target/claude.wp2app 0_ru.t9=local/words/ru.t9 0_en.t9=local/words/en.t9
    APP=$PWD/local/sdk/target/app-wp3.bin FIXTURES=$PWD/local/chat-flash bin/sdk-env uv run --locked python $PWD/chat/trial.py 33800 $PWD/local/runs/chat

With the terminal open on the emulated watch, and the watch paired as for the gallery (without a command, `client.py` prompts):

    bin/sdk-env uv run --locked python $PWD/terminal/client.py --hci-port 33770 battery "accent 3"

Its trial, `commands` or `trouble`, with `APP` as above and `FIXTURES=$PWD/local/terminal-flash`:

    bin/sdk-env uv run --locked python $PWD/terminal/trial.py commands 33770 $PWD/local/runs/terminal

Rehearsing an update (`$UTILS` is the cmf-watch-utils checkout, `$PY` its `.venv/bin/python`):

    bin/sdk-env uv run --locked wp2apps ota-image --model wp3 --app $PWD/local/sdk/target/app-wp3.bin --output $PWD/local/ota/full.bin
    $PY update/rehearse.py pair local/runs/paired
    $PY update/rehearse.py local/ota/full.bin local/runs/update --nor local/runs/paired/nor.bin --rom local/runs/paired/run/compat.bin

A watch in normal use fetches about 2 MB of the package; one in the QR code screen fetches all 45 MB. Do not run
`radio/pair.py` on a watch that `rehearse.py pair` made: a new secret only counts after a restart.

Files named `emulator-only-*` skip first-time setup with a patch that needs the emulator's ROM. Never flash them.

## Flashing a real watch safely

The rule is: prove every change in the emulator first, and only then point `flash/deploy.py` at the watch. Nothing
reaches hardware unless you pass `--watch` (the only CMF watch in range) or `--address ADDRESS`; without them `deploy.py`
and the other senders talk only to the emulator.

- **First boot factory-resets the watch and formats the app volume.** A freshly flashed loader starts empty; install
  packages after it, not before.
- **Close the Apps menu on the watch before `deploy.py`.** It installs the loader first, then each package, over the
  existing pairing — no re-pairing needed.
- **On Linux, BLE notifications can arrive twice and corrupt a transfer.** `deploy.py` repeats notifications to rehearse
  this (`DOUBLE=1`); `cmf-watch-utils`' `ota_client` carries the de-duplication filter. Flash from a host where that
  filter is in place.
- **Recovery.** A rejected transfer or a resource-version mismatch leaves the watch on the QR upgrade screen; that is
  recoverable over Bluetooth by sending the stock image (a watch on that screen fetches the whole ~45 MB package, a
  watch in normal use only ~2 MB). An image the bootloader itself refuses has **no known way back without opening the
  watch** — so never flash a firmware the emulator has not accepted, and never an `emulator-only-*` build.
- Rehearse a whole firmware update first with `update/rehearse.py` (transfer whole, cut short, damaged, and from the QR
  screen). The install it models is `cmf-watch-utils`', not the watch's real bootloader, so it catches transfer bugs,
  not a bad image.

## Writing apps

An app is a Rust crate built against the SDK and loaded by our loader; it needs no firmware changes. The apps here are
the worked examples: `photo/` (gallery), `terminal/`, `dino/` and `chat/`. The pattern:

- Split the crate: `app/core/` holds the logic and drawing with no watch dependency (unit-testable with `cargo test`,
  and previewable — see `dino/app/core/examples/preview.rs`), `app/src/` is the thin watch glue (input, framebuffer,
  storage). The watch's screen is reached through the SDK's ABI; see the SDK's `docs/abi-*.md`.
- Link the crate into the SDK and build it:

      ln -s ../../../../terminal/app local/sdk/sdk/examples/terminal   # add "examples/terminal" to that Cargo.toml's members
      bin/sdk-env scripts/build-app terminal 1                          # 1 is the app slot

- Make a virtual flash with the loader and your package, then run it in the emulator before going near hardware:

      bin/prepare local/terminal-flash local/sdk/target/loader-wp3.wp2app local/sdk/target/terminal.wp2app
      APP=$PWD/local/sdk/target/app-wp3.bin FIXTURES=$PWD/local/terminal-flash bin/emu

- Crown input: a positive `delta` is clockwise, which moves a selection up; `r -80` in the emulator is one detent
  forward. Each app's `src/` shows how it maps the crown and taps.

Tests: `python3 -m unittest discover -s tests -t .`, and `cargo test` in `terminal/app/core`, `dino/app/core` and `chat/app/core`.

Expects cmf-watch-utils in `~/Documents/External/cmf-watch-utils`, or `CMF_WATCH_UTILS`.
