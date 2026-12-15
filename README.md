# BinModemAPK

This is not official.

An Android app for [BinModem](https://github.com/CasualArclamp/BinModem), the
dial-up softmodem in Rust by CasualArclamp. The modem is BinModem's own: the
`BinModem/` submodule, at upstream 6.4.2, used as it is. The interface is this
app's own, written for a phone: nothing of BinModem's desktop window is used.

## What it does

![Call, Terminal and Fax, on an Android emulator](docs/phone.png)

Five pages under a bar of tabs, and a strip at the top that always says what
the call is doing (Idle, Dialling, Connecting, Online, Faxing), its modulation
and rates, and whether the line is up.

- **Call**: open the line (a SIP account, or the phone's own microphone and
  speaker), type a number, pick the mode, and Call, Answer or Hang up. An
  incoming SIP call shows a banner with Answer and Decline. During a call: the
  modulation, the rates each way, error control and compression, the time
  and the received level. With the line open, **Scopes**: the spectrum and a
  spectrogram (0 to 4 kHz, the last five seconds), an oscilloscope of the last
  20 ms, and the receiver's constellation: the last 16384 symbols, each pixel
  as bright as the symbols that fell on it. A **V.8** key beside the mode: off, the call is that mode alone.
- **Terminal**: what the modem says, through a terminal emulator (ANSI
  colours, 80 columns fitted to the screen), and what you type: AT commands,
  or a board's menus once connected. A row of keys a phone keyboard lacks
  (Esc, Tab, Ctrl-C, arrows, `+++`, Enter); with the keyboard up the page
  keeps the terminal in view.
- **Fax**: pick a document with **Photos** (Google Photos, or Android's photo
  picker) or **Files** (Files, Drive, Downloads; pictures and PDFs). Send it
  as text or photo in black and white, or in grey or colour (JPEG) to a
  machine that reads it, at standard or fine resolution, with a preview.
  **Receive** answers the next call as a fax. Pages that arrive are shown,
  and can be saved as PNG.
- **Log**: every step of the line and the call, timed, with Copy all: what to
  read when a call does not go through.
- **Settings**: the SIP account, the line, V.8 and V.8 bis, error control
  and compression,
  V.92 PCM upstream, answering automatically, sound (hearing the call, the
  output device and its volume, what is heard of a fax call -- all of it,
  the handshake until the pages start, or none -- the sound-card line's input,
  a test tone), recording
  calls (stereo WAV), the drive level, extra AT commands, the fax machine's
  name, ECM, V.34 fax and T.38 (surer over the internet, but its pages go as
  data and make no sound: off, a fax stays sound on the call and can be
  heard), and the terminal's font.

Modes: V.92, V.90, V.91, V.34, x2, K56flex, V.32bis, V.32, V.22bis, V.23,
V.21, Bell 212A, Bell 103, Bell 202, HST, V.33 and V.ARC (as BinModem has
them).

## How it is put together

- `android/src/engine.rs`: the modem on a thread of its own. BinModem's
  `Modem` and its line -- `sip::Line` or `line::Duplex` (the sound card) --
  stepped the way BinModem's headless `modem-sip` steps them. The interface
  sends it commands and reads a snapshot of the call, the terminal's bytes,
  the log and received pages.
- `android/src/ui/`: the interface (egui), one file a page.
- `android/src/doc.rs`: pictures (image) and PDFs (hayro) made into fax pages.
- `android/res`: the launcher icon: BinModem's window icon, the one its
  `.exe` carries (eframe's, which BinModem uses as its own), at each
  density and as an adaptive icon.
- `android/src/lib.rs`: Android around it: the microphone permission, the
  soft keyboard, the system bars, and the file picker
  (`android/java/.../MainActivity.java`, a NativeActivity with Android's
  pickers added; a picked file is copied into the app's private storage).

Of BinModem the app uses the crates `modem`, `sip`, `line`, `fax` and
`terminal` (the escape-sequence decoder; the drawing is the app's).

To look at the interface without a phone (Linux, needs ALSA, PipeWire and X11):

    cd android && BINMODEM_PAGE=fax cargo run --release --example preview

`BINMODEM_PAGE` is `call`, `terminal`, `fax`, `log` or `settings`;
`BINMODEM_SIZE=411x731` sets the size in points, `BINMODEM_PICK=<file>` is
what the picker hands back, and `BINMODEM_SOFT_KEYBOARD` draws as if a
keyboard came up for a text box.

## Tested

`android/tests/engine_pair.rs` runs two of the app's engines on one machine,
each on a SIP account pointing at the other (real SIP and RTP on localhost):
V.34 connects at 33 600 and carries text both ways, V.92 connects with PCM
upstream (56 000 / 24 000), x2 connects (54 666 / 28 800), and a fax delivers
its page.

    cd android && cargo test --release --test engine_pair

The interface was run on an x86_64 Android 11 emulator: typing in the SIP
fields, `ATI` in the terminal, and a photo picked through the Photos key.
Not yet on a phone against a real SIP provider.

## Limits

- arm64-v8a only, Android 8.0 (API 26) or newer (AAudio).
- x2 and V.92 PCM need a SIP line in PCMU end to end.

## Building

    git clone --recursive https://github.com/ooper1234/BinModemAPK
    cd BinModemAPK
    ANDROID_HOME=~/Android/Sdk ./build-apk.sh    # -> BinModem.apk

Needs Rust, a JDK, and an Android SDK with build-tools, a platform and the NDK.
Without `KEYSTORE`/`KEYSTORE_PASS`/`KEY_ALIAS` set, a debug key is generated in
`android/debug.keystore`.

## License

GPL-3.0-or-later, as upstream.
