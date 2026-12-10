> [!NOTE]
> Based on [Siris01/discord-fluent](https://github.com/Siris01/discord-fluent).

# Discord Fluent

Generate CSS that replaces Discord's default emoji images with Microsoft Fluent or Google Noto emoji. The available styles are Fluent 3D, Color, Flat, High Contrast and Animated, and Noto 2D and 3D. The Fluent default stylesheet uses the same static 3D images as the 3D stylesheet.

## Showcase

<table>
<tr><td>Normal</td><td><img src="assets/normal.png" /></td></tr>
<tr><td>Animated</td><td><img src="assets/animated.gif" /></td></tr>
<tr><td>3D</td><td><img src="assets/3d.png" /></td></tr>
<tr><td>Color</td><td><img src="assets/color.png" /></td></tr>
<tr><td>Flat</td><td><img src="assets/flat.png" /></td></tr>
<tr><td>High Contrast</td><td><img src="assets/high-contrast.png" /></td></tr>
<tr><td>Noto 2D</td><td><img src="assets/noto_2d.png" /></td></tr>
<tr><td>Noto 3D</td><td><img src="assets/noto_3d.png" /></td></tr>
</table>

## Use the stylesheets

Use a Discord client modification or patched client that supports custom CSS. Choose one stylesheet from `public/css` and paste it into the client's custom CSS settings. `fluent_default.css` and `fluent_3d.css` both use static Fluent 3D images. The stylesheets reference the image sources over the network. The animated Fluent style falls back to the static 3D image when no animation is available.

## Generate the stylesheets

Install Rust and Git, clone this repository, and initialize its submodules. The source repositories are located in `emojis-source/`.

On Windows (PowerShell):

```powershell
$env:GIT_LFS_SKIP_SMUDGE = "1"
git submodule update --init --recursive
```

On Linux:

```bash
GIT_LFS_SKIP_SMUDGE=1 git submodule update --init --recursive
```

Skipping Git LFS downloads avoids fetching the large animated image files; the generator uses their paths to build URLs.

Install [just](https://github.com/casey/just) and run all three stages from the repository root:

```bash
just run
```

Alternatively, run each stage separately:

```bash
cargo run -- data
cargo run -- discord
cargo run -- generate
```

1. `data` downloads the current [Unicode emoji test data](https://unicode.org/Public/emoji/latest/emoji-test.txt) and indexes the local Fluent and Noto sources. It writes one global correspondence file per family: `public/data/fluent.json` and `public/data/noto.json`.
2. `discord` downloads the current [Discord emoji export](https://github.com/Paillat-dev/discord-emojis) and creates the Discord-supported correspondences in `public/data/fluent_discord.json` and `public/data/noto_discord.json`.
3. `generate` reads the correspondence files and writes the stylesheets to `public/css`.

After running `data` and `discord`, print Unicode entries absent from the Discord-supported mapping with `just debug` or `cargo run -- debug`. Each line contains the emoji, code points, qualification status, and name. The command compares the Fluent mappings by default; use `cargo run -- debug --target noto` to compare Noto, and `--data PATH` to select another mapping directory. It reports Discord support, not missing images in an emoji family.

To use local inputs, pass their paths to the relevant stage:

```bash
cargo run -- data --emoji-test path/to/emoji-test.txt --fluent path/to/fluentui-emoji --animated path/to/fluentui-emoji-animated --noto path/to/noto-emoji
cargo run -- discord --export path/to/emojis.json
cargo run -- generate
```

The upstream submodules are pinned by this repository. Update their checked-out revisions separately when newer images are needed. The Unicode and Discord downloads use their respective latest upstream data unless local inputs are supplied.

Run `cargo run -- help` or `cargo run -- help <command>` to see the CLI options and their defaults.

## Image sources

| Source | Contents and selection |
| --- | --- |
| [microsoft/fluentui-emoji](https://github.com/microsoft/fluentui-emoji) | Selected official source for 3D PNG and Color, Flat and High Contrast SVG assets. Each emoji has metadata containing its Unicode sequence. |
| [microsoft/fluentui-emoji-animated](https://github.com/microsoft/fluentui-emoji-animated) | Selected official source for animated PNGs. Coverage is partial and the files use Git LFS. |
| [googlefonts/noto-emoji](https://github.com/googlefonts/noto-emoji) | Selected official source for Noto 2D SVG and 3D PNG assets, organized by Unicode code points. |

Microsoft's two Fluent repositories are MIT licensed. Noto's README says that most image resources are Apache 2.0 and fonts are SIL OFL 1.1, but its linked license file and image licensing have unresolved clarification requests ([#583](https://github.com/googlefonts/noto-emoji/issues/583), [#592](https://github.com/googlefonts/noto-emoji/issues/592)). Consult the upstream terms when redistributing assets. Unicode data has its own [terms of use](https://www.unicode.org/terms_of_use.html).

## Limitations

- The CSS replaces emoji in chat and reactions, not in the emoji picker.
- Loading a channel with many emoji can temporarily slow down the client.
- Coverage varies by source and style. Fluent does not provide country flag images, and not every emoji has an animated version.
- Some multi-person and skin-tone sequences may not have corresponding images in a given source.
