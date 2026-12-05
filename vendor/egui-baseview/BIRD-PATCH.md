# Local patch

Source: https://github.com/BillyDM/egui-baseview at ec70c3fe6b2f070dcacbc22924431edbe24bd1c0.

On Windows the editor window never took keyboard focus, so a host such as Reaper kept every key and the preset name field could not be typed in. Upstream's `windows_keyboard_workaround` grabs focus after every click on any control, and on Windows baseview passes no keys on to the host while it has focus, so the spacebar and the computer keyboard would stop reaching the DAW. This copy takes focus only while a text field is being edited and hands it back to the host's window when editing ends (`src/window.rs`, `src/windows_focus.rs`, `winapi` on Windows only). Nothing else is changed.
