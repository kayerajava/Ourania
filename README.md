# Ourania

![Ourania follows Claude Code through a TypeScript project. Below it: a change to keep or take back, an answer about the whole folder, Git and the terminal in a dark theme, and a DeluxeMenus file shown as the menu that players see](docs/readme.png)

Ourania is a code editor for Windows that shows what Claude Code does while it does it. You see the file it is in, the lines it changes, and you keep or take back each change. It is also an editor for [DeluxeMenus](https://github.com/HelpChat/DeluxeMenus) files, with the menu next to its YAML.

## Install

Get `Ourania-<version>-setup.exe` from the [latest release](https://github.com/kayerajava/Ourania/releases/latest) and run it. It installs for your user only and needs no administrator. You can remove it in the Windows settings like any other program.

The setup is not signed yet, so Windows may warn you. Choose **More info** and then **Run anyway**.

Some things need another program:

- **Claude** needs [Claude Code](https://claude.com/claude-code), installed and signed in.
- **Changes and commits** need [Git](https://git-scm.com).
- **Item pictures** and the tooltip font come from your own Minecraft installation, version 1.21.4 or newer.

## Claude

**Watch Claude Code.** Open the Claude tab beside Files and press Connect Claude Code. This adds a small plugin to your Claude Code, and the same place removes it again. Sessions that you start afterwards, in a terminal or in the Claude app, show which files they read and edit. With Follow Claude on, Ourania opens each file as Claude gets to it. What it learns about a session stays on your computer.

**Ask Claude.** Ctrl Shift A asks about the open folder. Claude can edit several files, and you keep or take back each change afterwards. With a menu open you can also choose This menu: Claude then works on a copy, and your file changes when you save.

## Editing

- Colors for JavaScript, TypeScript, Python, Java, Kotlin, Rust, Go, C, C++, PHP, Lua, Bash, HTML, CSS, Markdown, JSON, YAML and TOML
- Two files side by side, folding, several cursors, and a preview for Markdown
- Search for files, commands, text in all files, and names in the open file
- Git: marks beside changed lines, a list of changed files, commits, and changing the branch
- A terminal below the editor
- Five themes, and your own in a file

There is no completion or error checking for programming languages yet.

## Menus

Open a DeluxeMenus file and the menu appears on the right. Click a slot to change its item, name, lore and colors, or drag it to another slot. Only the lines you change are written, so your comments stay. Type `%` to search the placeholders of PlaceholderAPI. To try it, open the `examples` folder and pick `kits.yml`.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl O | Open a folder |
| Ctrl P | Find a file |
| Ctrl Shift P | Find a command |
| Ctrl Shift F | Search in all files |
| Ctrl Shift O | Go to a place in the file |
| Ctrl G | Go to a line |
| F8 | Go to the next problem |
| Ctrl Shift A | Ask Claude |
| Ctrl Shift D | Show the changes in the file |
| Ctrl J | Show or hide the terminal |
| Ctrl \ | Two files side by side |
| Ctrl B | Show or hide the right panel |
| Ctrl , | Settings |

## Settings

The settings window has a button that opens `settings.json`. On Windows it is in `%APPDATA%\Ourania`, and it stays there when you remove Ourania.

Ourania can show on your Discord profile what you are doing. This is off until you turn it on, and file and folder names are separate options that are off too.

## Build it yourself

You need Git and [Rust](https://rustup.rs). On Windows, Rust also needs the C++ build tools of Visual Studio, and its installer offers to get them for you. The first build takes several minutes. So far Ourania has only been tested on Windows.

```sh
git clone https://github.com/kayerajava/Ourania.git
cd Ourania
cargo run
```

A new version in `Cargo.toml` on `master` becomes a release: GitHub runs the tests, builds the setup, tries it and publishes it.

## License and credits

Ourania is under the [MIT License](LICENSE). The files below keep their own licenses.

The font is [Inter](https://github.com/rsms/inter), under the [SIL Open Font License](assets/fonts/OFL.txt). The icons are from the [Solar icon set](https://www.figma.com/community/file/1166831539721848736) by 480 Design, licensed under CC BY 4.0. The placeholder list comes from the [PlaceholderAPI wiki](https://wiki.placeholderapi.com) and the LuckPerms wiki.

Ourania is not affiliated with Mojang, Microsoft, Anthropic or Discord.
