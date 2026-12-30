# Niceland — Bringing macOS's native Dynamic Island to Windows

The most faithful macOS Dynamic Island for Windows.

Niceland is an independent Windows desktop widget built in Rust. It puts media controls, timers and notifications at the top of your screen. The island splits when music and a timer are active together and merges when one stops.

**M4 preview · 0.4.6** · Windows x64 · Direct2D and DirectComposition

## Try it

Click the island to expand it. Move horizontally along the top edge to reveal the toolbar. Open the grid to find more widgets, or right-click the island for settings.

- Control playback, see a live audio spectrum and run a stopwatch or focus timer.
- Preview notifications briefly and mute individual apps. Windows Notification Center keeps the history.
- Keep notes, stage files, search visible text with Windows OCR and monitor system load.
- Check local coding assistant activity. Codex quota reset times appear when available in local session logs.

## Build on Windows

Install stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. From PowerShell in the project directory, run

~~~powershell
cargo build --locked --release --bin IslandMotion
.\target\release\IslandMotion.exe
~~~

The executable retains the development name **IslandMotion**. The signed add-on bundle in **catalog/** is embedded at compile time. Its Rust source is in [island-addons.rs](src/bin/island-addons.rs). Building the main application requires no signing key.

## Privacy and permissions

Missing covers use the default artwork from a local Apple Music installation when available. Notification access requires a registered Windows app identity and user permission. Clipboard history is opt-in. Local activity and quota information may be incomplete or delayed. Muting an app affects Niceland only.

This preview has no public update feed.

## License and attribution

See [LICENSE](LICENSE) for the GNU GPL v3 terms. Application icons identify their respective products and belong to their owners. Niceland is an independent project and is not affiliated with Apple, Microsoft or the developers of the featured apps.

Interface icons from [Phosphor](https://phosphoricons.com/) v2.1.1 are distributed under the [included license](src/phosphor/LICENSE).
