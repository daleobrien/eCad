# Adding custom fonts (Inter, JetBrains Mono)

The app doesn't bundle any fonts yet:

- Text on the drawing and the panels uses the Mac's system font (SF Pro).
- Pin names and numbers use Menlo.
- Turned text uses Helvetica Neue, because the SVG renderer can't find the system font by name.
- SVG export asks for Helvetica or Arial, and Menlo for pins.

Bundling Inter and JetBrains Mono makes the drawing look the same everywhere. It also makes turned text match level text.

Both fonts are free under the SIL Open Font License, which allows bundling them in an app as long as the licence file goes with them.

## 1. Download them

In Terminal:

```sh
cd ~/Code/eCad
mkdir -p crates/ecad-app/assets/fonts /tmp/fonts && cd /tmp/fonts
```

Then download the two zips into `/tmp/fonts`:

- **Inter:** open <https://github.com/rsms/inter/releases/latest> and download `Inter-<version>.zip`.
- **JetBrains Mono:** open <https://github.com/JetBrains/JetBrainsMono/releases/latest> and download `JetBrainsMono-<version>.zip`.

Unzip them:

```sh
for z in *.zip; do unzip -oq "$z" -d "${z%.zip}"; done
```

## 2. Copy just the files the app needs

Use the fixed-weight `.ttf` files rather than the "Variable" ones, because GPUI handles fixed weights more reliably.

```sh
F=~/Code/eCad/crates/ecad-app/assets/fonts
cp "$(find . -name 'Inter-Regular.ttf' | head -1)"          $F/
cp "$(find . -name 'Inter-SemiBold.ttf' | head -1)"         $F/
cp "$(find . -name 'JetBrainsMono-Regular.ttf' | head -1)"  $F/
cp "$(find . -path '*Inter*' -name 'LICENSE*' | head -1)"   $F/Inter-OFL.txt
cp "$(find . -path '*JetBrains*' -name 'OFL.txt' | head -1)" $F/JetBrainsMono-OFL.txt
ls -l $F
```

You should end up with three `.ttf` files and two licence files, under 1 MB in total. If a `find` comes back empty, the zip layout may have changed. This will show where the files are:

```sh
find . -name '*.ttf' | grep -E 'Regular|SemiBold'
```

Installing the fonts with Homebrew (`brew install --cask font-inter font-jetbrains-mono`) only puts them on your Mac. The app would still look different on other machines, so copy them into the project as above.

## 3. Wiring them into the app

Once the files are in `crates/ecad-app/assets/fonts`, these are the code changes:

- **Build the files into the app.** Use `include_bytes!` for each `.ttf` and register them with GPUI at startup with `cx.text_system().add_fonts(...)`.
- **Drawing text.** In `render/primitives.rs`, `face_font` sets the fonts:
  - `Face::Sans` uses `Inter`.
  - `Face::Bold` uses `Inter` with `FontWeight::SEMIBOLD`.
  - `Face::Mono` uses `JetBrains Mono`.
  - Keep the system fonts as the fallback if loading fails.
- **Turned text.** In `render/text_svg.rs`, `Face::svg_font` names the families. Also give the same font files to the SVG renderer, so turned labels match level ones.
- **SVG export.** In `ecad-core/src/svg.rs`, `Font::SANS` and `Font::MONO` should name Inter and JetBrains Mono first, with the current fonts after them as fallbacks.
- **Panels and toolbar (optional).** Switching them to Inter too is a one-line change to the root element's font. You might prefer to keep the Mac look there.
- **Docs.** Update `using.md` and the progress log in `rust-port-plan.md`.
