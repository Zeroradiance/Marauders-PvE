# launcher/: the window players start from

`launcher.pyw` (Tkinter) manages saves, settings and difficulty, starts the stand-in backend and the game in offline
mode, and puts the game folder back to stock when the game closes.

| File | What it's for |
|---|---|
| `launcher.pyw` | The window. Background threads hand UI work back with `self.ui(fn)`, never touching Tk directly |
| `saves.py` | Save slots: new, copy, export, import |
| `report.py` | "Report a problem": one zip of logs and the latest crash, with player names and IDs scrubbed |
| `update.py` | Checks for a newer release |
| `test_ui.py`, `test_launcher.py` | Opens every dialog with temporary saves, at 150 % scaling too (`python launcher/test_ui.py`) |

## Beyond a solo launch

- **CO-OP (host):** the **CO-OP** button opens a box where you tick **Host: friends can join my raids** and read the
  address to give your friend. How a friend joins, and the joiner's side, are covered in [docs/COOP.md](../docs/COOP.md).
- **The LINUX page (Linux only):** a second way to start the game without Steam's launch option, the way the Faugus
  launcher does it — pick the Proton, the Wine prefix, extra launch parameters and environment variables, then **PLAY
  WITHOUT STEAM**. Its **START SECOND COPY** button runs a second copy of the game on the same PC as another player
  (its own save and its own Wine prefix) that joins your raid — the co-op test. Start your raid first (PLAY as host,
  with Host ticked in CO-OP), then start the second copy.
