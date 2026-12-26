# Ourania

![Ourania with a DeluxeMenus file open: the YAML on the left, the menu with its Minecraft items on the right, and a box to ask Claude for changes below it](docs/readme.png)

Ourania is a desktop editor for code and config files. It shows what Claude Code changes while it works, and you keep or take back each change. Open a [DeluxeMenus](https://github.com/HelpChat/DeluxeMenus) file and the menu appears next to its YAML. Change either one and the other follows.

## Install

You need Git and [Rust](https://rustup.rs). On Windows, Rust also needs the C++ build tools of Visual Studio, and its installer offers to get them for you. The first build takes several minutes.

```sh
git clone https://github.com/kayerajava/Ourania.git
cd Ourania
cargo run
```

To try it, open the `examples` folder with Ctrl O and pick `kits.yml`. So far Ourania has only been tested on Windows.

- **Item pictures** and the tooltip font come from your own Minecraft installation, version 1.21.4 or newer. Everything else works without it.
- **Claude** needs [Claude Code](https://claude.com/claude-code), installed and signed in.

## Claude

**Watch Claude Code.** Open the Claude tab beside Files and press Connect Claude Code. This adds a small plugin to your Claude Code, and the same place removes it again. Sessions that you start afterwards, in a terminal or in the Claude app, show which files they read and edit. With Follow Claude on, Ourania opens each file as Claude gets to it. What it learns about a session stays on your computer.

**Ask Claude.** Ctrl Shift A asks about the open folder. Claude can edit several files, and you keep or take back each change afterwards. With a menu open you can also choose This menu: Claude then works on a copy, and your file changes when you save.

## Git

Changed lines are marked beside the line numbers. The Git tab lists the changed files and commits the ones you pick. Ctrl Shift D shows the changes in the open file.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl O | Open a folder |
| Ctrl Shift P | Find a command |
| Ctrl P | Find a file |
| Ctrl Shift F | Search in all files |
| Ctrl Shift O | Go to a place in the file |
| Ctrl G | Go to a line |
| F8 | Go to the next problem |
| Ctrl Shift D | Show the changes in the file |
| Ctrl Shift A | Ask Claude |
| Ctrl J | Show or hide the terminal |
| Ctrl \ | Two files side by side |
| Ctrl N | New file |
| Ctrl S | Save |
| Ctrl W | Close the tab |
| Ctrl Shift T | Open the closed tab again |
| Ctrl B | Show or hide the right panel |
| Ctrl , | Settings |

## Settings

Settings, your own placeholders and the panel sizes are in `settings.json`. The settings window has a button that opens it. On Windows it is in `%APPDATA%\Ourania`.

Ourania can show on your Discord profile what you are doing. This is off until you turn it on, and file and folder names are separate options that are off too.

## License and credits

Ourania is under the [MIT License](LICENSE). The files below keep their own licenses.

The font is [Inter](https://github.com/rsms/inter), under the [SIL Open Font License](assets/fonts/OFL.txt). The icons are from the [Solar icon set](https://www.figma.com/community/file/1166831539721848736) by 480 Design, licensed under CC BY 4.0. The placeholder list comes from the [PlaceholderAPI wiki](https://wiki.placeholderapi.com) and the LuckPerms wiki.

Ourania is not affiliated with Mojang, Microsoft, Anthropic or Discord.
