"""Marauders Offline without PowerShell: the mode switch, saves and the Steam launch wrapper (Linux / Steam Deck, issue #127).

    python3 scripts/pvemode.py status | offline | online       the same switch as scripts/mode.ps1
    python3 scripts/pvemode.py install                          find the game, write config/game_path.txt, print setup
    python3 scripts/pvemode.py saves                            list saves (* = the one PLAY uses)
    python3 scripts/pvemode.py use <save id>                    pick the save the next game uses
    python3 scripts/pvemode.py new <name> [options]             make a save: --gear (packed stash), --money
                                                                (infinite), --cheat (both), --rows N
    python3 scripts/pvemode.py steam on | off                   whether the Steam launch option starts the mod
    python3 scripts/pvemode.py steam-run -- <Steam's %command%> what linux/marauders-offline.sh runs
    python3 scripts/pvemode.py protons                          the Proton builds found for a direct start
    python3 scripts/pvemode.py direct-run [--sid ID] [-- ARGS]  play a save without Steam's command (umu-run under
                                                                the Proton in config/linux_proton.txt)
    python3 scripts/pvemode.py joiner-run [--n N --addr A]      a second copy on this PC that joins the host's raid

On Linux the game runs under Proton, started by Steam. Marauders' launch option is set to
    "<this folder>/linux/marauders-offline.sh" %command%
and steam-run then does what the Windows launcher's PLAY does: activate the save, start the stand-in backend, switch the
game folder to offline, run the game (RaidGame-Win64-Shipping.exe instead of the EAC bootstrapper, as on Windows, with
UE4SS's dwmapi.dll proxy loaded native), and when it closes put the save back and the game folder back to stock.

Stdlib only, Python 3.9+ (SteamOS has Python but not Tk or Pillow). Windows keeps using mode.ps1 and the launcher; this
module works there too, but nothing on Windows calls it yet.
"""
import os
import random
import re
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "launcher"))
import saves  # noqa: E402  (stdlib only: launcher/saves.py)

LINUX = sys.platform.startswith("linux")
EXE_REL = os.path.join("RaidGame", "Binaries", "Win64", "RaidGame-Win64-Shipping.exe")
GAME_EXE = "RaidGame-Win64-Shipping.exe"
BOOTSTRAP = "raidgame.exe"  # what Steam starts: the EAC bootstrapper
GAME_PATH = os.path.join(ROOT, "config", "game_path.txt")
GAME_COPY = os.path.join(ROOT, "config", "game_copy.txt")  # the Rust launcher's own copy of the game
BACKUP = os.path.join(ROOT, "backup")
# #161: under Proton the game's own Windows steamclient64.dll (Binaries/Win64) is moved aside while offline (or swapped
# for Proton's with config/linux_steamclient.txt "proton"; "off" leaves it).
STEAMCLIENT_BACKUP = os.path.join(BACKUP, "steamclient64.dll.original")
STEAMCLIENT_SETTING = os.path.join(ROOT, "config", "linux_steamclient.txt")
# GBE mode (bridge/gbe_steam.txt): the Goldberg SteamEmulator fork (third-party/gbe_fork, LGPL-3.0) stands in for the
# real Steam at the dll level, because the title's "SYSTEM: FAIL" gate is platform-side: CheckCompletlyLoggedInYet
# reads IsSteamRunning()/GetPlatformBuildType()/GetPlatformPlayerID() and a Steam-less start answers "not running" no
# matter what the backend says (docs/SPLASH-PLAY-DEAD-CLICK-2026-12-24.md). ColdClientLoader-style (the emu's own
# fallback): the game's steam_api64.dll stays as shipped and GBE's experimental steamclient64.dll becomes the Steam
# backend behind it; identity from steam_settings/ beside the emu's steamclient, with the user's real SteamID so the
# backend's steam auth (native/steamshim.c SHIM_STEAM_ID, storage keys steam-<id>...) still matches.
GBE_FLAG = os.path.join(ROOT, "bridge", "gbe_steam.txt")
GBE_STEAMCLIENT = os.path.join(ROOT, "third-party", "gbe_fork", "extracted", "release",
                               "steamclient_experimental", "steamclient64.dll")
GBE_REG_DLL = r"C:\\steamemu\\steamclient64.dll"  # in-prefix windows path the emu's steamclient is copied to
GBE_REG_BACKUP = os.path.join(BACKUP, "gbe_steamclient_reg.txt")
GBE_STEAM_ID = "76561190000000000"  # the user's real SteamID: same as native/steamshim.c and the backend storage keys
DIRTY = os.path.join(BACKUP, "offline_applied")  # written once the folder is offline, removed once it's stock again
STEAM_SETTING = os.path.join(ROOT, "config", "linux_offline.txt")  # "off": the launch option starts the stock game
SAVE_SETTING = os.path.join(ROOT, "config", "linux_save.txt")  # the save steam-run plays (else the last played)
STANDIN_PORT = 7350
STEAM_APPID = "1789480"  # Marauders: SteamAppId for a direct start, and the compatdata folder's name
# The LINUX page's settings (the launcher writes them; Faugus-style direct start, no Steam command):
PROTON_SETTING = os.path.join(ROOT, "config", "linux_proton.txt")    # the Proton folder a direct start runs under
PREFIX_SETTING = os.path.join(ROOT, "config", "linux_prefix.txt")    # the Wine prefix (else Steam's compatdata)
JOINER_PREFIX_SETTING = os.path.join(ROOT, "config", "linux_prefix_joiner.txt")  # the joiner's own prefix (else a sibling of the host's)
ARGS_SETTING = os.path.join(ROOT, "config", "linux_launch_args.txt")  # extra game parameters, one line
ENV_SETTING = os.path.join(ROOT, "config", "linux_env.txt")          # KEY=VALUE lines, one per line
BACKEND_SETTING = os.path.join(ROOT, "bridge", "backend.txt")        # host:port the game is pointed at offline; pvenet reads it
COOP_JOIN = os.path.join(ROOT, "config", "coop_join.txt")  # host[:port] to join once at the menu; the mod deletes it
COOP_LAST = os.path.join(ROOT, "config", "coop_last.txt")  # the last address joined, to fill the box next time
# What offline adds to Binaries/Win64 (and UE4SS's own output); online removes exactly these. Same list as mode.ps1.
ADDED = ["dwmapi.dll", "UE4SS.dll", "UE4SS-settings.ini", "Mods", "UE4SS.log", "UE4SS_ObjectDump.txt", "CXXHeaderDump",
         "Mappings.usmap", "../../Content/Paks/LogicMods",
         "../../Content/Characters/MainPlayer/Meshes/BodieF", "../../Content/Characters/MainPlayer/Meshes/HeadF",
         "../../Content/Characters/MainPlayer/Meshes/AccessorieF", "../../Content/Characters/MainPlayer/MesheF"]
MOD_DIRS_WITH_ROOT = ("PvEDirector", "PvEBridge")


def finish_pve_mod(mods, root):
    """Tell the copied Rust mod where the project is. Returns what to tell the player when it cannot run."""
    dlls = os.path.join(mods, "PvEMod", "dlls")
    if not all(os.path.isfile(os.path.join(dlls, f)) for f in ("main.dll", "pve_mod.dll")):
        return "PvE mod not built: run scripts/build-mod.sh"
    with open(os.path.join(dlls, "pveproject.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(root + "\n")
    return None


_launch_log = None  # steam-run: backend/linux_launch.log, where say() and the game's own output also go (#161)


def say(text):
    print(text, flush=True)
    if _launch_log:
        _launch_log.write(time.strftime("%H:%M:%S ") + text + "\n")
        _launch_log.flush()


# What Steam and Proton were given, for a report: Steam runs the launch option with no terminal, so without this a
# failed start leaves nothing to read (#161).
LAUNCH_LOG_ENV = ("SteamAppId", "SteamGameId", "SteamClientLaunch", "STEAM_COMPAT_DATA_PATH", "STEAM_COMPAT_TOOL_PATHS",
                  "STEAM_COMPAT_CLIENT_INSTALL_PATH", "STEAM_COMPAT_INSTALL_PATH", "STEAM_RUNTIME", "WINEDLLOVERRIDES",
                  "PRESSURE_VESSEL_FILESYSTEMS_RO", "PRESSURE_VESSEL_FILESYSTEMS_RW")


LAUNCH_LOG = os.path.join(ROOT, "backend", "linux_launch.log")


def open_launch_log(argv, path=None):
    global _launch_log
    path = path or LAUNCH_LOG
    try:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        _launch_log = open(path, "w", encoding="utf-8")
    except OSError as e:
        print(f"Marauders Offline: can't write {path}: {e}", file=sys.stderr, flush=True)
        return
    # Steam's own log (steam-<appid>.log with PROTON_LOG=1) shows stderr: say where this log is, in case it's not
    # the folder the player looks in (#161)
    print("Marauders Offline: launch log at " + path, file=sys.stderr, flush=True)
    say((argv[0] if argv else "run") + ", Python " + sys.version.split()[0] + ": " + " ".join(argv[1:]))
    for k in LAUNCH_LOG_ENV + tuple(sorted(k for k in os.environ if k.startswith("PROTON_"))):
        if k in os.environ:
            say(f"  {k}={os.environ[k]}")


# Paths ----------------------------------------------------------------------------------------------------------------
def wine_path(path):
    """A Linux path as Windows programs under Wine/Proton see it: drive Z: is the Linux root. The Lua mods run inside
    the game, so the project root they read (pveproject.lua) has to be in this form."""
    path = path if path.startswith("/") else os.path.abspath(path)
    return "Z:" + path.replace("\\", "/")


def project_root_for_mods():
    root = wine_path(ROOT) if LINUX else os.path.abspath(ROOT).replace("\\", "/")
    return root.rstrip("/") + "/"


def path_problem(path):
    """Why the mods can't use a folder, or None. They open files by this path, and non-ASCII letters don't survive."""
    if any(ord(c) > 126 or ord(c) < 32 for c in path):
        return f"the path has letters the mods can't open: {path}"
    return None


def played_game():
    """The folder a running host plays from: the Rust launcher's copy when there is one, else the Steam folder."""
    try:
        with open(GAME_COPY, encoding="utf-8") as f:
            copy = f.readline().strip()
    except OSError:
        copy = ""
    return copy if copy and is_game(copy) else read_game()


def read_game():
    try:
        with open(GAME_PATH, encoding="utf-8") as f:
            return f.readline().strip() or None
    except OSError:
        return None


def is_game(folder):
    return bool(folder) and os.path.isfile(os.path.join(folder, EXE_REL))


# Finding the game ----------------------------------------------------------------------------------------------------
def steam_roots():
    """Steam's own folders: the native install, the old ~/.steam link, Flatpak; or the registry's on Windows."""
    if os.name == "nt":
        try:
            import winreg
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as k:
                return [winreg.QueryValueEx(k, "SteamPath")[0]]
        except OSError:
            return []
    home = os.path.expanduser("~")
    return [os.path.join(home, p) for p in (".local/share/Steam", ".steam/steam", ".steam/root",
                                            ".var/app/com.valvesoftware.Steam/.local/share/Steam")]


def library_folders(vdf_text):
    """The "path" entries of a libraryfolders.vdf (every Steam library, SD cards included)."""
    import re
    return [m.replace("\\\\", "\\") for m in re.findall(r'"path"\s+"([^"]+)"', vdf_text)]


def find_game(roots=None):
    libs = []
    for root in roots if roots is not None else steam_roots():
        if not os.path.isdir(root):
            continue
        libs.append(root)
        vdf = os.path.join(root, "steamapps", "libraryfolders.vdf")
        try:
            with open(vdf, encoding="utf-8", errors="replace") as f:
                libs += library_folders(f.read())
        except OSError:
            pass
    seen = set()
    for lib in libs:
        real = os.path.realpath(lib)
        if real in seen:
            continue
        seen.add(real)
        common = os.path.join(lib, "steamapps", "common")
        try:
            names = sorted(os.listdir(common))
        except OSError:
            continue
        for name in names:
            if is_game(os.path.join(common, name)):
                return os.path.join(common, name)
    return None


# Is the game running? --------------------------------------------------------------------------------------------------
def game_running():
    if LINUX:
        # Wine processes keep the Windows exe's path in their command line.
        for pid in os.listdir("/proc"):
            if not pid.isdigit():
                continue
            try:
                with open(f"/proc/{pid}/cmdline", "rb") as f:
                    cmd = f.read().replace(b"\0", b" ").lower()
            except OSError:
                continue
            if GAME_EXE.lower().encode() in cmd and b"pvemode" not in cmd:
                return True
        return False
    if os.name == "nt":
        import ctypes
        enc = f"cp{ctypes.windll.kernel32.GetOEMCP()}"
        out = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {GAME_EXE}", "/NH"], capture_output=True, text=True,
                             encoding=enc, errors="replace", creationflags=0x08000000).stdout or ""
        return GAME_EXE[:20].lower() in out.lower()
    return False


# The switch (scripts/mode.ps1) -----------------------------------------------------------------------------------------
class Folder:
    def __init__(self, game):
        self.game = game
        self.bin = os.path.join(game, "RaidGame", "Binaries", "Win64")
        self.ini = os.path.join(game, "RaidGame", "Binaries", "pgos_res", "pgos_config.ini")
        self.intro = os.path.join(game, "RaidGame", "Content", "Movies", "LoadingScreen.mp4")
        self.ini_backup = os.path.join(BACKUP, "pgos_config.ini.original")
        self.intro_backup = os.path.join(BACKUP, "LoadingScreen.mp4.original")

    def mode(self):
        return "offline" if os.path.exists(os.path.join(self.bin, "dwmapi.dll")) else "online"

    def backups(self):
        os.makedirs(BACKUP, exist_ok=True)
        if not os.path.exists(self.ini_backup):
            shutil.copy2(self.ini, self.ini_backup)
        if not os.path.exists(self.intro_backup) and os.path.exists(self.intro):
            shutil.copy2(self.intro, self.intro_backup)

    def offline(self):
        self.backups()
        ue4ss = os.path.join(ROOT, "tools", "ue4ss")
        shutil.copy2(os.path.join(ue4ss, "dwmapi.dll"), self.bin)
        shutil.copy2(os.path.join(ue4ss, "UE4SS.dll"), self.bin)
        if LINUX:
            patch_ue4ss_for_wine(os.path.join(self.bin, "UE4SS.dll"))
        shutil.copy2(os.path.join(ROOT, "config", "UE4SS-settings.ini"), self.bin)
        mods = os.path.join(self.bin, "Mods")
        if os.path.exists(mods):
            shutil.rmtree(mods)
        shutil.copytree(os.path.join(ue4ss, "Mods"), mods)
        ours = os.path.join(ROOT, "mods")
        for name in sorted(os.listdir(ours)):
            if os.path.isdir(os.path.join(ours, name)):
                shutil.copytree(os.path.join(ours, name), os.path.join(mods, name), dirs_exist_ok=True)
        shutil.copy2(os.path.join(ROOT, "config", "mods.txt"), mods)
        # The mods find the project's files (saves, art, native/*.dll) through require("pveproject").
        root = project_root_for_mods()
        for m in MOD_DIRS_WITH_ROOT:
            scripts = os.path.join(mods, m, "Scripts")
            if os.path.isdir(scripts):
                with open(os.path.join(scripts, "pveproject.lua"), "w", encoding="utf-8", newline="\n") as f:
                    f.write(f'return "{root}"\n')
        problem = finish_pve_mod(mods, root)
        if problem:
            say(problem)
        ours_intro = os.path.join(ROOT, "assets", "intro", "LoadingScreen.mp4")
        skip = os.path.join(ROOT, "assets", "loading", "skip_intro.mp4")
        if setting(os.path.join(ROOT, "config", "skip_intro.txt")).lower() == "on" and os.path.exists(skip):
            ours_intro = skip
        if os.path.exists(ours_intro) and os.path.exists(self.intro):
            shutil.copy2(ours_intro, self.intro)
        female = os.path.join(ROOT, "assets", "female", "pak", "RaidGame", "Content")
        if os.path.isdir(female):
            shutil.copytree(female, os.path.join(self.game, "RaidGame", "Content"), dirs_exist_ok=True)
        # PGOS -> the local backend, but on a port that REFUSES the websocket upgrade (default
        # 7351, the console port). Probed 2026-12-22: 7350 answers the ws handshake with 101 and
        # the client's PGOS layer then stalls waiting for its own protocol -- silent hang, no
        # enter-menu, no failure panel; a dead port silently retries instead. A refusing port
        # (7351 answers plain HTTP 200) gives the client a definitive failure, which is the state
        # that ran its enter-menu step (lobby character + main overlay); the leftover social-failure
        # panel is PgosOverlay's, which splash.lua's clickPlay hides. Port overridable with
        # bridge/pgos_port.txt; host follows bridge/backend.txt. The nakama HTTP leg is redirected
        # by pvenet via bridge/backend.txt, not by this ini.
        host, port = "127.0.0.1", 7351
        try:
            with open(os.path.join(ROOT, "bridge", "backend.txt"), encoding="utf-8") as f:
                bh, _, _ = f.read().strip().rpartition(":")
            if bh:
                host = bh
        except OSError:
            pass
        try:
            with open(os.path.join(ROOT, "bridge", "pgos_port.txt"), encoding="utf-8") as f:
                p = f.read().strip()
            if p.isdigit():
                port = int(p)
        except OSError:
            pass
        with open(self.ini_backup, encoding="utf-8", errors="replace") as f:
            lines = f.read().splitlines()
        out = []
        for line in lines:
            key = line.split("=", 1)[0].strip()
            if key == "socket_base_url":
                line = f"socket_base_url = ws://{host}:{port}"
            elif key == "http_base_url":
                line = f"http_base_url = http://{host}:{port}"
            elif key == "log_level":
                # 3 = max native tracing; the dll writes a file log under the pgos path's /logs dir.
                # Needed to see InitSdk/auth-gate/PersistentConn progress offline (vanilla ships 0).
                line = "log_level = 3"
            elif key == "log_to_console_enable":
                # the file log is ctlog-encrypted; the console leg is plaintext and lands in our
                # launch stdout, which is the only readable native PGOS trace.
                line = "log_to_console_enable = 1"
            elif key == "title_id":
                # Vanilla ships this EMPTY while the dll falls back to hardcoded 5cxdjr for the wire
                # headers; the exe-side online-layer enablement is suspected to read the CONFIG value
                # (slice31 §3h H-ini). Fill it so config and wire agree.
                line = "title_id = 5cxdjr"
            out.append(line)
        with open(self.ini, "w", encoding="ascii", errors="replace", newline="\r\n") as f:
            f.write("\n".join(out) + "\n")
        with open(DIRTY, "w", encoding="utf-8") as f:
            f.write(self.game + "\n")
        if os.path.exists(GBE_FLAG):
            gbe_steam(self)

    def online(self):
        # UE4SS.log goes with the rest; keep it first, as the launcher does on Windows: it's the only record of why a
        # modded start failed (#161: the game sat on an error box under Proton and the log was gone after).
        log = os.path.join(self.bin, "UE4SS.log")
        if os.path.exists(log):
            try:
                shutil.copyfile(log, os.path.join(ROOT, "backend", "last_game.log"))
            except OSError:
                pass
        for rel in ADDED:
            p = os.path.normpath(os.path.join(self.bin, rel))
            if os.path.isdir(p) and not os.path.islink(p):
                shutil.rmtree(p)
            elif os.path.lexists(p):
                os.remove(p)
        if os.path.exists(STEAMCLIENT_BACKUP):  # (#161: Proton's bridge put in for the offline start)
            shutil.copy2(STEAMCLIENT_BACKUP, os.path.join(self.bin, "steamclient64.dll"))
            os.remove(STEAMCLIENT_BACKUP)
        gbe_ss = os.path.join(self.bin, "steam_settings")  # (GBE: the emu's identity folder goes with the swap)
        if os.path.isdir(gbe_ss):
            shutil.rmtree(gbe_ss)
        prefix = chosen_prefix(self.game)
        if prefix:
            gbe_reg_restore(prefix)  # (GBE: SteamClientDll64 back to the prefix's own steamclient)
        if os.path.exists(self.ini_backup):
            shutil.copy2(self.ini_backup, self.ini)
        if os.path.exists(self.intro_backup):
            shutil.copy2(self.intro_backup, self.intro)


# Unused on purpose: hiding these folders makes Denuvo show "Something went wrong / repair itself /
# this game has opted to require anti-cheat" and refuse to play (2026-12-22). The real fix is the
# upstream PvE route of running without Denuvo at all; keep these for that, do not re-enable blind.
AC_DIRS = [
    os.path.join("drive_c", "Program Files", "Denuvo Anti-Cheat"),
    os.path.join("drive_c", "Program Files (x86)", "EasyAntiCheat_EOS"),
]


# The wine prefix root holds pfx/; the AC folders live under pfx/drive_c (2026-12-22: joining without
# pfx made ac_off a silent no-op and Denuvo stayed attached to every playtest).
def ac_off(prefix):
    for src in AC_DIRS:
        src = os.path.join(prefix, "pfx", src)
        dst = src + ".pve-off"
        if os.path.isdir(src) and not os.path.lexists(dst):
            os.rename(src, dst)


def ac_on(prefix):
    for src in AC_DIRS:
        src = os.path.join(prefix, "pfx", src)
        dst = src + ".pve-off"
        if os.path.isdir(dst) and not os.path.lexists(src):
            os.rename(dst, src)


def setting(path, default=""):
    try:
        with open(path, encoding="utf-8") as f:
            return f.readline().strip() or default
    except OSError:
        return default


def recover():
    """Puts the folder back to stock if the last offline game never got to (killed, suspended, power lost). Every
    command runs this first. Returns whether it had to."""
    if not os.path.exists(DIRTY) or game_running():
        return False
    try:
        with open(DIRTY, encoding="utf-8") as f:
            game = f.readline().strip()
    except OSError:
        game = ""
    game = game if is_game(game) else read_game()
    if not is_game(game):
        say("The game folder was left offline, but it can't be found to put back: run 'pvemode.py online' once it can.")
        return False
    Folder(game).online()
    saves.settle()
    say("The last offline game didn't close cleanly: the game folder is back to stock and the save is put back.")
    return True


# The stand-in backend --------------------------------------------------------------------------------------------------
def port_open(port):
    with socket.socket() as s:
        s.settimeout(0.3)
        return s.connect_ex(("127.0.0.1", port)) == 0


def start_standin(port=STANDIN_PORT, timeout=15, data_dir=None, name=None):
    """Starts backend/nakama_standin.py and waits until it answers. data_dir/name: a co-op joiner's own save folder
    and display name (--dir/--name, as scripts/launch-helpers.ps1's Start-Standin passes them). Returns
    (process or None, problem or None)."""
    if port_open(port):
        return None, None
    backend = os.path.join(ROOT, "backend")
    err = os.path.join(backend, "standin_err.log")
    cmd = [sys.executable, "-I", os.path.join(backend, "nakama_standin.py"), "--port", str(port)]
    if data_dir:
        cmd += ["--dir", data_dir]
    if name:
        cmd += ["--name", name]
    proc = subprocess.Popen(cmd,
                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            start_new_session=LINUX)
    deadline = time.time() + timeout
    while time.time() < deadline:
        if port_open(port):
            return proc, None
        if proc.poll() is not None:
            break
        time.sleep(0.25)
    why = ""
    try:
        with open(err, encoding="utf-8") as f:
            lines = [l.strip() for l in f if l.strip()]
            why = lines[-1] if lines else ""
    except OSError:
        pass
    if proc.poll() is None:
        proc.kill()
    return None, (f"the offline backend stopped: {why} (backend/standin_err.log)" if why else
                  f"the offline backend didn't answer on port {port} within {timeout} s (backend/server.log)")


def stop(proc):
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(5)
        except subprocess.TimeoutExpired:
            proc.kill()


# The second copy's account -------------------------------------------------------------------------------------------
SERVER_URL_SETTING = os.path.join(ROOT, "config", "server_url.txt")


def social_command(port, save_dir, server):
    """The second copy's own stand-in: it answers as whoever that copy's token says it is."""
    binary = os.path.join(ROOT, "target", "release", "pgos-standin" + ("" if LINUX else ".exe"))
    return [binary, "--port", str(port), "--log", os.path.join(save_dir, "pgos-wire.log"), "--server", server,
            "--token-file", os.path.join(save_dir, "config", "account_token")]


def point_social(ini, port):
    """Points the game's social address at this PC's port. Returns (what was written, what was there)."""
    with open(ini, encoding="ascii", errors="replace", newline="") as f:
        before = f.read()
    after = re.sub(r"(?m)^((?:socket|http)_base_url\s*=\s*\w+://)[^\r\n]*", rf"\g<1>127.0.0.1:{port}", before)
    with open(ini, "w", encoding="ascii", errors="replace", newline="") as f:
        f.write(after)
    return after, before


def unpoint_social(ini, written, before):
    """Puts the address back, unless something else rewrote the file since (the host closing puts stock back)."""
    try:
        with open(ini, encoding="ascii", errors="replace", newline="") as f:
            if f.read() != written:
                return
        with open(ini, "w", encoding="ascii", errors="replace", newline="") as f:
            f.write(before)
    except OSError as e:
        say(f"joiner-run: couldn't put the social address back: {e}")


# The second copy's identity ------------------------------------------------------------------------------------------
STEAM_ID_BASE = 76561197960265728  # an ordinary account is this plus a 32-bit number (crates/pve-launcher/src/player.rs)


def joiner_steam_id(save_dir):
    """The second copy's own Steam ID, made once: the server knows each player by it."""
    path = os.path.join(save_dir, "player_id.txt")
    kept = setting(path)
    if kept.isdigit() and STEAM_ID_BASE < int(kept) <= STEAM_ID_BASE + 0xFFFFFFFF:
        return kept
    made = str(STEAM_ID_BASE + 1 + random.SystemRandom().randrange(0xFFFFFFFF))
    os.makedirs(save_dir, exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(made + "\n")
    return made


def point_steam_client(reg):
    """The registry text with both of Steam's client libraries at the emulator in C:\\steamemu."""
    section = "[Software\\\\Valve\\\\Steam\\\\ActiveProcess]"
    lines = reg.splitlines()
    start = next((i for i, line in enumerate(lines) if line.startswith(section)), None)
    if start is None:
        start = len(lines) + 1
        lines += ["", section]
    for key, value in (('"SteamClientDll"=', GBE_REG_DLL.replace("client64", "client")),
                       ('"SteamClientDll64"=', GBE_REG_DLL)):
        end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("[")), len(lines))
        at = next((i for i in range(start + 1, end) if lines[i].startswith(key)), None)
        if at is None:
            lines.insert(start + 1, f'{key}"{value}"')
        else:
            lines[at] = f'{key}"{value}"'
    return "\n".join(lines) + "\n"


def joiner_steam(prefix, steam_id):
    """GBE mode for the second copy: the emulator in the joiner's own prefix, under its own Steam ID. The prefix is
    the joiner's alone and every joiner start points it again, so nothing is put back afterwards."""
    emu = os.path.join(prefix, "pfx", "drive_c", "steamemu")
    ss = os.path.join(emu, "steam_settings")
    os.makedirs(ss, exist_ok=True)
    for name in ("steamclient64.dll", "steamclient.dll"):
        shutil.copy2(GBE_STEAMCLIENT, os.path.join(emu, name))
    with open(os.path.join(ss, "steam_appid.txt"), "w", encoding="utf-8") as f:
        f.write(STEAM_APPID + "\n")
    with open(os.path.join(ss, "configs.user.ini"), "w", encoding="utf-8") as f:
        f.write(f"[user::general]\naccount_name=MaraudersPvE\naccount_steamid={steam_id}\n")
    reg = os.path.join(prefix, "pfx", "user.reg")
    with open(reg, encoding="utf-8", errors="surrogateescape") as f:
        text = f.read()
    with open(reg, "w", encoding="utf-8", errors="surrogateescape") as f:
        f.write(point_steam_client(text))


def server_address():
    """Where the game is pointed for its backend (bridge/backend.txt, as pvenet.dll reads it)."""
    host, _, port = setting(BACKEND_SETTING).rpartition(":")
    return (host, int(port)) if host and port.isdigit() else ("127.0.0.1", STANDIN_PORT)


def server_answers(address):
    try:
        with socket.create_connection(address, timeout=2):
            return True
    except OSError:
        return False


# Steam's %command% ----------------------------------------------------------------------------------------------------
def game_command(argv, game=None):
    """Steam's command line with the EAC bootstrapper (RaidGame.exe) swapped for the game itself, as the Windows
    launcher starts it. Returns (argv, game folder) or (None, None) when there's no RaidGame.exe in it.
    Steam's command can come twice (a launch option with %command% in it twice): everything up to the first
    RaidGame.exe is then a whole command of its own, and only the last one is run. Swapping the first one ran the
    game with Steam's wrapper chain as its arguments, and the game stopped on an error box (#161, 2026-11-23)."""
    exes = [i for i, a in enumerate(argv) if os.path.basename(a.replace("\\", "/")).lower() == BOOTSTRAP]
    if len(exes) > 1:
        say("Steam's command holds the game twice (is %command% in the launch option twice?): running the last one.")
        argv = argv[exes[-2] + 1:]
    for i, arg in enumerate(argv):
        if os.path.basename(arg.replace("\\", "/")).lower() == BOOTSTRAP:
            folder = os.path.dirname(arg)
            if not is_game(folder) and is_game(game):
                folder = game
            return argv[:i] + [os.path.join(folder, EXE_REL)] + argv[i + 1:] + ["-nosplash"], folder
        if os.path.basename(arg.replace("\\", "/")).lower() == GAME_EXE.lower():
            folder = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(arg))))
            return argv + ["-nosplash"], folder
    return None, None


def dll_overrides(current):
    """WINEDLLOVERRIDES with UE4SS's proxy loaded native: Wine uses its own dwmapi.dll otherwise."""
    parts = [p for p in (current or "").split(";") if p and not p.lower().startswith("dwmapi=")]
    return ";".join(parts + ["dwmapi=n,b"])


def chosen_save():
    sid = setting(SAVE_SETTING)
    ids = [s["id"] for s in saves.listing() if not s.get("damaged")]
    if sid in ids:
        return sid
    return ids[0] if ids else None  # listing() is newest-played first


# #161: UE4SS's init calls SetDefaultDllDirectories/AddDllDirectory, which under Wine breaks the game's own later
# LoadLibraryExW("steamclient64.dll") ("Unable to load library" box). Same as UE4SS issue #345. The game folder's copy
# gets these KERNEL32 imports renamed to harmless no-ops (names no longer than the originals, written after the 2-byte
# hint). Found and tested under Proton by a player (2026-12-02).
WINE_IMPORT_SWAPS = {b"SetDefaultDllDirectories": b"GetCurrentProcess", b"AddDllDirectory": b"GetStdHandle",
                     b"RemoveDllDirectory": b"GetCurrentProcess"}


def pe_import_name_offsets(data, dll=b"KERNEL32.DLL"):
    """{import name: file offset of the name string} for one DLL's by-name imports in a PE32+ image."""
    import struct
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("not a PE file")
    nsec, opt_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    if struct.unpack_from("<H", data, opt)[0] != 0x20B:
        raise ValueError("not PE32+")
    imp_rva = struct.unpack_from("<I", data, opt + 112 + 8)[0]  # data directory 1: imports
    secs = [struct.unpack_from("<IIII", data, opt + opt_size + i * 40 + 8) for i in range(nsec)]

    def off(rva):
        for vsize, va, raw_size, raw in secs:
            if va <= rva < va + max(vsize, raw_size):
                return raw + rva - va
        raise ValueError(f"RVA {rva:#x} outside the sections")
    found = {}
    d = off(imp_rva)
    while True:
        ilt, _, _, name_rva, iat = struct.unpack_from("<IIIII", data, d)
        if not name_rva:
            return found
        n = off(name_rva)
        if data[n:data.index(b"\0", n)].upper() == dll:
            t = off(ilt or iat)
            while True:
                entry = struct.unpack_from("<Q", data, t)[0]
                if not entry:
                    break
                if not entry >> 63:
                    s = off(entry & 0x7FFFFFFF) + 2  # skip the hint
                    found[data[s:data.index(b"\0", s)]] = s
                t += 8
        d += 20


def patch_ue4ss_for_wine(path):
    """Rename UE4SS.dll's DLL-search-path imports in place (see WINE_IMPORT_SWAPS). Logs what it did; never raises."""
    try:
        with open(path, "rb") as f:
            data = bytearray(f.read())
        names = pe_import_name_offsets(bytes(data))
        done = []
        for old, new in WINE_IMPORT_SWAPS.items():
            if old in names:
                s = names[old]
                data[s:s + len(old)] = new + b"\0" * (len(old) - len(new))
                done.append(old.decode())
        if done:
            with open(path, "wb") as f:
                f.write(data)
        say(f"  UE4SS.dll for Wine: {', '.join(done) or 'nothing to change'} (#161)")
    except (OSError, ValueError, IndexError) as e:
        say(f"  couldn't patch UE4SS.dll for Wine: {e}")


class Stop(Exception):
    pass


def proton_steamclient():
    """Proton's steamclient64.dll in the game's Wine prefix (its lsteamclient bridge to the Linux Steam client), and the
    prefix's registry value that tells the game where Steam's client DLL is. Either can be None."""
    pfx = os.environ.get("STEAM_COMPAT_DATA_PATH")
    if not pfx:
        return None, None
    dll = os.path.join(pfx, "pfx", "drive_c", "Program Files (x86)", "Steam", "steamclient64.dll")
    reg = None
    try:
        with open(os.path.join(pfx, "pfx", "user.reg"), encoding="utf-8", errors="replace") as f:
            for line in f:
                if line.startswith('"SteamClientDll64"='):
                    reg = line.split("=", 1)[1].strip()
                    break
    except OSError:
        pass
    return (dll if os.path.isfile(dll) else None), reg


def use_proton_steamclient(folder):
    """#161: the modded start stops on a message box, "Unable to load library steamclient64.dll". The exe's protected
    startup code calls LoadLibraryExW("steamclient64.dll", 0, LOAD_WITH_ALTERED_SEARCH_PATH) and shows that box (MessageBoxW,
    title "Error") when it returns null; found statically at RVA 0xb4d28c5 (2026-11-29). By then SteamAPI_Init has
    already loaded Proton's C:/Program Files (x86)/Steam/steamclient64.dll fine (three Proton builds' logs).
    A bare name finds the game's own Binaries/Win64 copy first. Putting Proton's copy there (builds 26-49) didn't help,
    so by default ("remove") the file is moved aside for the offline start, and the bare name can only reach the module
    already loaded. config/linux_steamclient.txt: "proton" keeps the old copy, "off" leaves the folder alone.
    Folder.online() puts the game's own file back either way. A guess, logged either way."""
    if os.path.exists(GBE_FLAG):
        say("  GBE mode on: the emulator's steamclient64.dll stays in Binaries/Win64 (#161's move-aside stands down)")
        return
    dll, reg = proton_steamclient()
    say(f"  Proton's steamclient64.dll: {dll or 'not found'}; registry SteamClientDll64: {reg or 'not set'}")
    mode = setting(STEAMCLIENT_SETTING, "remove")
    if mode == "off" or not os.environ.get("STEAM_COMPAT_DATA_PATH"):
        return
    mine = os.path.join(folder.bin, "steamclient64.dll")
    try:
        if os.path.exists(mine) and not os.path.exists(STEAMCLIENT_BACKUP):
            os.makedirs(BACKUP, exist_ok=True)
            shutil.copy2(mine, STEAMCLIENT_BACKUP)
        if mode == "proton" and dll:
            shutil.copy2(dll, mine)
            say("  Binaries/Win64/steamclient64.dll: Proton's for this start (the game's own goes back when it closes)")
        elif os.path.exists(mine):
            os.remove(mine)
            say("  Binaries/Win64/steamclient64.dll: moved aside for this start (it goes back when the game closes)")
    except OSError as e:
        say(f"  couldn't change Binaries/Win64/steamclient64.dll: {e}")


def gbe_reg_point(prefix):
    r"""The real steam_api64.dll locates the running Steam's client through HKCU\Software\Valve\Steam\ActiveProcess's
    SteamClientDll64 (the prefix's user.reg) -- that's why the app-dir copy of the emu's steamclient never loaded (a
    2026-12-24 boot still printed "Loaded 'C:\Program Files (x86)\Steam\steamclient64.dll'"). Copy the emu's
    steamclient to <prefix>/pfx/drive_c/steamemu/ and rewrite that key to it while wine is idle (every offline()
    call site is); the original line goes to backup/ for online() to put back."""
    dst = os.path.join(prefix, "pfx", "drive_c", "steamemu")
    os.makedirs(dst, exist_ok=True)
    shutil.copy2(GBE_STEAMCLIENT, os.path.join(dst, "steamclient64.dll"))
    reg = os.path.join(prefix, "pfx", "user.reg")
    try:
        with open(reg, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        say("  GBE: can't read the prefix's user.reg; SteamClientDll64 left alone")
        return
    old, out, insec, hit = [], [], False, False
    for line in lines:
        if line.startswith("["):
            insec = line.startswith("[Software\\\\Valve\\\\Steam\\\\ActiveProcess]")
        if insec and line.startswith('"SteamClientDll64"='):
            old.append(line)
            out.append('"SteamClientDll64"="' + GBE_REG_DLL + '"')
            hit = True
        else:
            out.append(line)
    if not hit:
        say("  GBE: no SteamClientDll64 in the prefix's user.reg; left alone")
        return
    with open(GBE_REG_BACKUP, "w", encoding="utf-8") as f:
        f.write("\n".join(old) + "\n")
    with open(reg, "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")
    say("  GBE: prefix SteamClientDll64 -> C:\\steamemu\\steamclient64.dll (the emu's; original line in backup/)")


def gbe_reg_restore(prefix):
    """online() side of gbe_reg_point: the original SteamClientDll64 line back, and the emu's copy gone."""
    if os.path.exists(GBE_REG_BACKUP):
        reg = os.path.join(prefix, "pfx", "user.reg")
        try:
            with open(reg, encoding="utf-8") as f:
                lines = f.read().splitlines()
            with open(GBE_REG_BACKUP, encoding="utf-8") as f:
                old = f.read().splitlines()
            insec = False
            for i, line in enumerate(lines):
                if line.startswith("["):
                    insec = line.startswith("[Software\\\\Valve\\\\Steam\\\\ActiveProcess]")
                if insec and line.startswith('"SteamClientDll64"='):
                    lines[i] = old[0]
            with open(reg, "w", encoding="utf-8") as f:
                f.write("\n".join(lines) + "\n")
            os.remove(GBE_REG_BACKUP)
        except OSError:
            pass
    emu = os.path.join(prefix, "pfx", "drive_c", "steamemu")
    if os.path.isdir(emu):
        shutil.rmtree(emu)


def gbe_steam(folder):
    """GBE mode (bridge/gbe_steam.txt): ColdClientLoader-style steamclient swap -- the game's own steam_api64.dll
    stays exactly as shipped (Denuvo sees an untouched module) and GBE's experimental steamclient64.dll becomes the
    Steam backend the real steam_api talks to, so the game sees a running Steam with the user's real identity and the
    native splash gate (IsSteamRunning/GetPlatformBuildType/GetPlatformPlayerID) passes like a vanilla Steam boot.
    The emu's README fallback: keep the original steam_api(64).dll with the steamclient build of the emu -- the
    experimental steam_api64.dll build is the one that wants a generated steam_interfaces.txt, and without it the game
    died on an "Unable to create interface ISteamUser" box before any window showed (2026-12-24 boot tests). Config
    goes beside the emu's steamclient (steam_settings/ in Binaries/Win64); the real steamclient64.dll backs up under
    the name online() restores from, and online() removes steam_settings/."""
    client = os.path.join(folder.bin, "steamclient64.dll")
    os.makedirs(BACKUP, exist_ok=True)
    if os.path.exists(client) and not os.path.exists(STEAMCLIENT_BACKUP):
        shutil.copy2(client, STEAMCLIENT_BACKUP)
    shutil.copy2(GBE_STEAMCLIENT, client)
    ss = os.path.join(folder.bin, "steam_settings")
    os.makedirs(ss, exist_ok=True)
    with open(os.path.join(ss, "steam_appid.txt"), "w", encoding="utf-8") as f:
        f.write(STEAM_APPID + "\n")
    with open(os.path.join(ss, "configs.user.ini"), "w", encoding="utf-8") as f:
        f.write("[user::general]\naccount_name=MaraudersPvE\naccount_steamid=" + GBE_STEAM_ID + "\n")
    prefix = chosen_prefix(folder.game)
    if prefix:
        gbe_reg_point(prefix)
    say("  GBE: steamclient64.dll swapped for the emulator's (steam_api64.dll untouched); steam_settings identity "
        "written beside it (real steamclient in backup/)")


def steam_run(argv):
    """The Steam launch option: plays the chosen save offline, or runs Steam's command untouched when switched off."""
    if not argv:
        sys.exit("steam-run: nothing to run (the launch option needs %command% after the script)")
    open_launch_log(argv)
    recover()
    if setting(STEAM_SETTING, "on").lower() == "off":
        say("Marauders Offline is switched off ('pvemode.py steam on' switches it back on): starting the stock game.")
        os.execvp(argv[0], argv)
    cmd, game = game_command(argv, read_game())
    if not cmd:
        say("steam-run: no RaidGame.exe in Steam's command, so it runs unchanged: " + " ".join(argv))
        os.execvp(argv[0], argv)
    for problem in (path_problem(ROOT), None if is_game(game) else f"no {EXE_REL} under {game}"):
        if problem:
            say("Marauders Offline can't start: " + problem)
            sys.exit(1)
    if read_game() != game:
        with open(GAME_PATH, "w", encoding="utf-8") as f:
            f.write(game + "\n")
    sid = chosen_save()
    if not sid:
        sid = saves.create("Save 1", False)
        say("No saves yet: made 'Save 1'.")
    folder, standin, proc = Folder(game), None, None

    def interrupted(signum, _frame):
        raise Stop(signum)

    for sig in (signal.SIGTERM, signal.SIGINT, getattr(signal, "SIGHUP", None)):
        if sig is not None:
            signal.signal(sig, interrupted)
    try:
        saves.activate(sid)
        if os.path.exists(os.path.join(ROOT, "bridge", "offline_backend")):
            standin, problem = start_standin()
            if problem:
                say("Marauders Offline can't start: " + problem)
                sys.exit(1)
        folder.offline()
        say(f"Marauders Offline: playing save '{sid}'. The game folder goes back to stock when the game closes.")
        env = dict(os.environ, WINEDLLOVERRIDES=dll_overrides(os.environ.get("WINEDLLOVERRIDES")))
        say("running: " + " ".join(cmd))
        # Proton's and the game's own output (the steamclient64 error of #161 is printed there) into the same log
        out = _launch_log if _launch_log else None
        use_proton_steamclient(folder)
        # Started from the game folder, as the EAC bootstrapper starts the game for a stock launch (#161: offline the game
        # said "unable to load library steamclient64.dll"; Binaries/Win64 holds the game's own Windows steamclient64.dll,
        # a guess at the difference). Which steamclient files are there goes in the log.
        for rel in ("steamclient64.dll", os.path.join(os.path.dirname(EXE_REL), "steamclient64.dll")):
            say(f"  {rel}: {'present' if os.path.exists(os.path.join(game, rel)) else 'absent'}")
        say("  working folder: " + game)
        proc = subprocess.Popen(cmd, env=env, cwd=game, stdout=out, stderr=subprocess.STDOUT if out else None)
        proc.wait()
        say(f"the game exited with code {proc.returncode}")
    except Stop:
        say("Marauders Offline: stopped; tidying up.")
        if proc and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
    finally:
        # The bootstrapper's child can outlive Proton's process for a moment: wait for the game itself to go.
        deadline = time.time() + 20
        while game_running() and time.time() < deadline:
            time.sleep(0.5)
        stop(standin)
        if not game_running():
            folder.online()
            saves.settle()
        else:
            say("The game is still running: the next start puts the game folder back.")
    return proc.returncode if proc else 1


# Direct start without Steam's command (the launcher's LINUX page) ----------------------------------------------------
def umu_run():
    """The umu-run launcher (what runs Windows games through Proton outside Steam, as the Faugus launcher does): the
    system's, or the Faugus launcher's own copy. None when neither is there."""
    found = shutil.which("umu-run")
    if found:
        return found
    faugus = os.path.expanduser("~/.local/share/faugus-launcher/umu-run")
    return faugus if os.access(faugus, os.X_OK) else None


def proton_dirs():
    """Installed Proton builds for the launcher's picker: Steam's own (steamapps/common) and its compatibility tools
    (compatibilitytools.d), each a folder with a 'proton' script. Sorted by name, de-duplicated by real path."""
    found, seen = [], set()
    for root in steam_roots():
        for base in (os.path.join(root, "steamapps", "common"), os.path.join(root, "compatibilitytools.d")):
            try:
                names = sorted(os.listdir(base))
            except OSError:
                continue
            for name in names:
                d = os.path.join(base, name)
                if not os.access(os.path.join(d, "proton"), os.X_OK):
                    continue
                real = os.path.realpath(d)
                if real in seen:
                    continue
                seen.add(real)
                found.append(d)
    found.sort(key=lambda p: os.path.basename(p).lower())
    return found


def default_prefix(game=None):
    """Steam's own prefix for the game (compatdata/<appid> in the game's library) when it's there: the prefix Steam
    already set the game up in, steamclient64.dll and all (#161)."""
    game = game or read_game()
    if not is_game(game):
        return None
    lib = os.path.dirname(os.path.dirname(os.path.dirname(os.path.realpath(game))))
    p = os.path.join(lib, "steamapps", "compatdata", STEAM_APPID)
    return p if os.path.isdir(p) else None


def chosen_proton():
    """The Proton a direct start runs under: config/linux_proton.txt when it's a Proton folder, else the first found."""
    want = setting(PROTON_SETTING)
    dirs = proton_dirs()
    if want:
        for d in dirs:
            if os.path.realpath(d) == os.path.realpath(want):
                return d
        if os.access(os.path.join(want, "proton"), os.X_OK):
            return want
    return dirs[0] if dirs else None


def chosen_prefix(game=None):
    """The Wine prefix a direct start uses: config/linux_prefix.txt, else Steam's prefix for the game, else a new one
    under the project (umu-run sets it up on first use)."""
    want = setting(PREFIX_SETTING)
    if want:
        return os.path.expanduser(want)
    game = game or read_game()
    pfx = default_prefix(game) if is_game(game) else None
    return pfx or os.path.join(ROOT, "prefix")


def joiner_prefix(n, game=None):
    """The second copy's own prefix: config/linux_prefix_joiner.txt, else a sibling of the host's prefix
    (compatdata/1789480-joiner<n>). Two copies can't share one prefix: the host's wineserver holds pfx.lock
    while its game runs and the joiner's wineserver blocks on that lock forever (found 2026-12-21 in the join
    test: the joiner's game never started)."""
    want = setting(JOINER_PREFIX_SETTING)
    if want:
        return os.path.expanduser(want)
    host = chosen_prefix(game)
    return os.path.join(os.path.dirname(host), os.path.basename(host) + "-joiner" + str(n))


LEGACYCOMPAT = os.path.expanduser("~/.local/share/Steam/legacycompat")


def seed_prefix_steam_files(prefix):
    """The Steam client files the game needs in its prefix (steamclient64.dll and friends, #161). Proton is meant
    to copy them from legacycompat on launch, but that copy didn't fire for a brand-new joiner prefix
    (2026-12-21: the joiner's game exited 255 ~73 s in until the files were put there by hand). Copy the same set
    Proton would, only what's missing; idempotent, and a no-op if legacycompat isn't there."""
    dst = os.path.join(prefix, "pfx", "drive_c", "Program Files (x86)", "Steam")
    pairs = [("steamclient.dll", "steamclient.dll"), ("steamclient64.dll", "steamclient64.dll"),
             ("Steam.dll", "Steam.dll"), ("GameOverlayRenderer64.dll", "GameOverlayRenderer64.dll"),
             ("SteamService.exe", "steam.exe")]
    copied = []
    for src, tgt in pairs:
        s = os.path.join(LEGACYCOMPAT, src)
        t = os.path.join(dst, tgt)
        if os.path.isfile(s) and not os.path.exists(t):
            os.makedirs(dst, exist_ok=True)
            shutil.copy2(s, t)
            copied.append(tgt)
    if copied:
        say("  seeded the prefix's Steam files (Proton's copy didn't): " + ", ".join(copied))


def parse_env_lines(text):
    """KEY=VALUE lines (config/linux_env.txt, as the LINUX page's box holds them); blank and '#' lines are skipped.
    Returns (env, bad): bad lists the lines that had no '='."""
    env, bad = {}, []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            bad.append(line)
            continue
        key, _, value = line.partition("=")
        env[key.strip()] = value.strip()
    return env, bad


def read_env_extra():
    try:
        with open(ENV_SETTING, encoding="utf-8") as f:
            return parse_env_lines(f.read())[0]
    except OSError:
        return {}


def direct_env(proton, prefix, extra=None):
    """The environment umu-run needs for a direct start (the Faugus games.json pattern): which Proton, which prefix,
    and which Steam app the game is — its startup loads Steam's steamclient64.dll through the prefix (#161), so Steam
    itself has to be running for a direct start too.

    GAMEID is the one that matters most: umu-run derives the game's Steam app id from it (umu-<appid>) and OVERWRITES
    SteamAppId with the result, so without it the game starts itself to Steam as app "default" (or "0") and the Steam
    client refuses the handshake — "unable to initiate steamapi", the game exits. umu-<appid> is what makes the game
    identify as Marauders (1789480), the same thing a normal Steam PLAY sets up."""
    env = {"PROTONPATH": proton, "WINEPREFIX": prefix, "STEAM_COMPAT_DATA_PATH": prefix,
           "GAMEID": f"umu-{STEAM_APPID}",  # umu turns this into SteamAppId=1789480 (the app id the game must be)
           "SteamAppId": STEAM_APPID, "SteamGameId": STEAM_APPID}
    env.update(extra or {})
    return env


def _pick_save(sid=None):
    """The save a direct start plays: the one asked for, else the chosen one, else the first; makes one if none."""
    ids = [s["id"] for s in saves.listing() if not s.get("damaged")]
    if sid in ids:
        return sid
    want = setting(SAVE_SETTING)
    if want in ids:
        return want
    if not ids:
        return saves.create("Save 1", False)
    return ids[0]  # listing() is newest-played first


def direct_run(sid=None, extra_args=None):
    """PLAY without Steam's command (the launcher's LINUX page, Faugus-style): the same offline start as steam_run,
    with the game run through umu-run under the chosen Proton (config/linux_proton.txt) and prefix
    (config/linux_prefix.txt). Steam still has to be running: the game's startup loads Steam's steamclient64.dll
    through the prefix (#161). The game folder goes back to stock when the game closes, as with steam-run."""
    umu = umu_run()
    if not umu:
        sys.exit("direct-run: umu-run isn't installed (the Faugus launcher ships one, or install umu-launcher).")
    game = read_game()
    if not is_game(game):
        sys.exit("direct-run: no game folder set: run 'pvemode.py install' first.")
    if extra_args is None:  # the LINUX page's launch-parameters box (config/linux_launch_args.txt)
        extra_args = shlex.split(setting(ARGS_SETTING) or "")
    proton = chosen_proton()
    if not proton:
        sys.exit("direct-run: no Proton found or chosen: pick one on the launcher's LINUX page.")
    prefix = chosen_prefix(game)
    open_launch_log(["direct-run", "Proton: " + proton, "prefix: " + prefix])
    recover()
    sid = _pick_save(sid)
    say(f"Marauders Offline: playing save '{sid}' without Steam's command (Proton: {proton}).")
    with open(SAVE_SETTING, "w", encoding="utf-8") as f:
        f.write(sid + "\n")
    folder, standin, proc = Folder(game), None, None

    def interrupted(signum, _frame):
        raise Stop(signum)

    for sig in (signal.SIGTERM, signal.SIGINT, getattr(signal, "SIGHUP", None)):
        if sig is not None:
            signal.signal(sig, interrupted)
    try:
        saves.activate(sid)
        if os.path.exists(os.path.join(ROOT, "bridge", "offline_backend")):
            standin, problem = start_standin()
            if problem:
                say("Marauders Offline can't start: " + problem)
                sys.exit(1)
        folder.offline()
        say("The game folder goes back to stock when the game closes.")
        env = dict(os.environ)
        env.update(direct_env(proton, prefix, read_env_extra()))
        env["WINEDLLOVERRIDES"] = dll_overrides(env.get("WINEDLLOVERRIDES"))
        os.environ["STEAM_COMPAT_DATA_PATH"] = prefix  # for use_proton_steamclient below (#161)
        use_proton_steamclient(folder)
        cmd = [umu, os.path.join(game, EXE_REL), "-nosplash"] + list(extra_args or [])
        say("running: " + " ".join(cmd))
        say("  working folder: " + game)
        out = _launch_log
        proc = subprocess.Popen(cmd, env=env, cwd=game, stdout=out, stderr=subprocess.STDOUT if out else None)
        proc.wait()
        say(f"the game exited with code {proc.returncode}")
    except Stop:
        say("Marauders Offline: stopped; tidying up.")
        if proc and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
    finally:
        deadline = time.time() + 20
        while game_running() and time.time() < deadline:
            time.sleep(0.5)
        stop(standin)
        if not game_running():
            folder.online()
            saves.settle()
        else:
            say("The game is still running: the next start puts the game folder back.")
    return proc.returncode if proc else 1


def joiner_run(n=2, name=None, addr=None, res=None):
    """The second copy on this PC (the Linux answer to scripts/launch-joiner.ps1), for co-op and the join test (#26):
    another player with its own Steam ID (so its own account on the server), save folder and bridge, which joins the
    host at addr once its menu is up. Start the server and the host first; this leaves both alone, adds
    only the joiner's pieces, and runs the game through umu-run like a direct start. Its own %TEMP% keeps the game's
    single-instance lock apart (NOTES.md, "Co-op host+join attempt"); if the two copies still won't run side by side
    under one prefix, give the joiner its own via config/linux_prefix.txt and a second start."""
    umu = umu_run()
    if not umu:
        sys.exit("joiner-run: umu-run isn't installed (the Faugus launcher ships one, or install umu-launcher).")
    if not 2 <= n <= 9:
        sys.exit("joiner-run: the player number is 2 to 9.")
    game = played_game()
    if not is_game(game):
        sys.exit("joiner-run: no game folder set: run 'pvemode.py install' first.")
    name = name or f"Marauder{n}"
    addr = (addr or "127.0.0.1").strip()
    if Folder(game).mode() != "offline":
        sys.exit("joiner-run: the game folder isn't in offline mode: start the host first (PLAY).")
    proton = chosen_proton()
    if not proton:
        sys.exit("joiner-run: no Proton found or chosen: pick one on the launcher's LINUX page.")
    prefix = joiner_prefix(n, game)  # its own prefix: the host's wineserver holds the shared one's lock (#201 test)
    os.makedirs(prefix, exist_ok=True)
    seed_prefix_steam_files(prefix)  # a brand-new prefix otherwise boots without steamclient64.dll and exits 255
    server = server_address()
    if not server_answers(server):
        sys.exit(f"joiner-run: no server answers at {server[0]}:{server[1]}: start the server first.")
    save_dir = os.path.join(ROOT, "backend", "joiners", str(n))
    os.makedirs(save_dir, exist_ok=True)
    open_launch_log(["joiner-run", f"player {n} ({name}) joins {addr}", "Proton: " + proton],
                    os.path.join(ROOT, "backend", f"joiner{n}_launch.log"))
    say(f"Backend: the server at {server[0]}:{server[1]}, as its own player (raid files in {save_dir})")
    if os.path.exists(GBE_FLAG):
        # a new prefix has no registry yet, and Wine's update after a Proton change would undo what goes in
        wineboot_env = dict(os.environ, **direct_env(proton, prefix, read_env_extra()))
        subprocess.call([umu, "wineboot", "-u"], env=wineboot_env, stdout=_launch_log, stderr=subprocess.STDOUT
                        if _launch_log else None)
        steam_id = joiner_steam_id(save_dir)
        try:
            joiner_steam(prefix, steam_id)
        except OSError as e:
            sys.exit(f"joiner-run: couldn't give the second copy its own Steam ID: {e}")
        say(f"Steam ID: {steam_id}")
    else:
        say("joiner-run: GBE mode is off: both copies use one Steam ID, so the server sees one player")
    # Its bridge folder (tools drive each copy apart; PvEBridge loads its redirect only while the flag is there) and
    # its %TEMP% (the game's single-instance lock file lives there).
    bridge = os.path.join(ROOT, f"bridge{n}")
    os.makedirs(bridge, exist_ok=True)
    flag = os.path.join(ROOT, "bridge", "offline_backend")
    if os.path.exists(flag):
        shutil.copy2(flag, bridge)
    temp = os.path.join(ROOT, f"tmp{n}")
    os.makedirs(temp, exist_ok=True)
    # The mod joins the host once, at the menu (launch.lua reads and deletes coop_join.txt; #201).
    with open(COOP_JOIN, "w", encoding="utf-8") as f:
        f.write(addr + "\n")
    with open(COOP_LAST, "w", encoding="utf-8") as f:
        f.write(addr + "\n")
    env = dict(os.environ)
    env.update(direct_env(proton, prefix, read_env_extra()))
    env.update({"PVE_BRIDGE": wine_path(bridge).rstrip("/") + "/",   # the mods open these as Z: paths, like
                "PVE_BACKEND": wine_path(save_dir).rstrip("/") + "/",  # pveproject.lua's, and gsub backslashes anyway
                "TMP": wine_path(temp), "TEMP": wine_path(temp), "TMPDIR": temp})
    env["WINEDLLOVERRIDES"] = dll_overrides(env.get("WINEDLLOVERRIDES"))
    args = ["-windowed"] + ([f"-ResX={res[0]}", f"-ResY={res[1]}"] if res else []) + ["-nosplash"]
    cmd = [umu, os.path.join(game, EXE_REL)] + args
    say(f"Player {n} ({name}) joins {addr} once its menu is up (the mod does it 4 s in).")
    say("running: " + " ".join(cmd))
    # With a server set, the two copies are two players: the second gets its own stand-in with its own token
    # (pve-launcher account signin --player N), and the game reads that address as it starts.
    social, undo = None, None
    server = setting(SERVER_URL_SETTING)
    ini = Folder(game).ini
    proc = None
    try:
        if server:
            social_port = 7420 + n
            command = social_command(social_port, save_dir, server)
            if not os.path.isfile(command[0]) or port_open(social_port):
                say(f"joiner-run: no own stand-in on {social_port}: the second copy shows the first one's account")
            else:
                social = subprocess.Popen(command, cwd=ROOT, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                          stderr=subprocess.DEVNULL)
                undo = point_social(ini, social_port)
        proc = subprocess.Popen(cmd, env=env, cwd=game, stdout=_launch_log,
                                stderr=subprocess.STDOUT if _launch_log else None)
        code = proc.wait()
        say(f"the second copy exited with code {code}")
    finally:
        if undo:
            unpoint_social(ini, *undo)
        stop(social)
    return proc.returncode if proc else 1


# Commands ------------------------------------------------------------------------------------------------------------
def cmd_direct(rest):
    """direct-run [--sid ID] [-- extra game parameters]: the LINUX page's 'play without Steam'. Without '--' arguments,
    direct_run reads config/linux_launch_args.txt (the same box)."""
    sid = None
    if "--sid" in rest:
        i = rest.index("--sid")
        if i + 1 < len(rest):
            sid = rest[i + 1]
            del rest[i:i + 2]
    if rest[:1] == ["--"]:
        rest = rest[1:]
    extra = shlex.split(" ".join(rest)) if rest else None
    return direct_run(sid, extra)


def cmd_joiner(rest):
    """joiner-run [--n N] [--name NAME] [--addr HOST[:PORT]] [--resx N --resy N]: the LINUX page's second copy."""
    def value(flag, default=None):
        if flag in rest:
            i = rest.index(flag)
            if i + 1 < len(rest):
                return rest[i + 1]
        return default
    res = None
    rx, ry = value("--resx"), value("--resy")
    if rx and ry:
        res = (int(rx), int(ry))
    return joiner_run(int(value("--n", "2")), value("--name"), value("--addr"), res)


def cmd_protons(_):
    found = proton_dirs()
    if not found:
        return say("No Proton builds found (Steam's steamapps/common and compatibilitytools.d).")
    chosen = chosen_proton()
    for d in found:
        say(("* " if d == chosen else "  ") + d)
    return say("* = what a direct start uses now. umu-run: " + (umu_run() or "not found"))


def desktop_entry(apps=None):
    """Adds "Marauders Offline" to the desktop's app menu (Desktop Mode on a Deck): the launcher window, for saves and
    settings. Only when Tk and Pillow are there (SteamOS ships neither); PLAY in Steam works without it. Returns what to
    tell the player."""
    missing = []
    for module in ("tkinter", "PIL.ImageTk"):
        try:
            __import__(module)
        except ImportError:
            missing.append({"tkinter": "Tk (python3-tk)", "PIL.ImageTk": "Pillow (python3-pil, python3-pil.imagetk)"}[module])
    if missing:
        return ("\nThe launcher window (saves and settings, Desktop Mode) needs " + " and ".join(missing) + ", which this "
                "Python doesn't have. Not needed to play: use the commands below for saves.")
    apps = apps or os.path.join(os.path.expanduser("~"), ".local", "share", "applications")
    os.makedirs(apps, exist_ok=True)
    path = os.path.join(apps, "marauders-offline.desktop")
    icon = os.path.join(ROOT, "assets", "launcher", "icon.ico")
    with open(path, "w", encoding="utf-8") as f:
        f.write("[Desktop Entry]\nType=Application\nName=Marauders Offline\n"
                "Comment=Saves and settings for the Marauders offline mod\n"
                f'Exec="{sys.executable}" "{os.path.join(ROOT, "launcher", "launcher.pyw")}"\n'
                f'Path={ROOT}\n' + (f"Icon={icon}\n" if os.path.exists(icon) else "") +
                "Terminal=false\nCategories=Game;\n")
    os.chmod(path, 0o755)
    return f"\nAdded 'Marauders Offline' to your app menu ({path}): the launcher window for saves and settings."


def cmd_install():
    problem = path_problem(ROOT)
    if problem:
        sys.exit("Move this folder: " + problem)
    if sys.version_info < (3, 9):
        sys.exit("Python 3.9 or newer is needed (this is %d.%d)." % sys.version_info[:2])
    game = read_game() if is_game(read_game()) else find_game()
    if not game:
        sys.exit("Couldn't find Marauders in your Steam libraries. Write the game's folder (the one holding RaidGame) "
                 "into config/game_path.txt and run this again.")
    with open(GAME_PATH, "w", encoding="utf-8") as f:
        f.write(game + "\n")
    os.makedirs(os.path.join(ROOT, "backend", "saves"), exist_ok=True)
    saves.adopt_existing()
    wrapper = os.path.join(ROOT, "linux", "marauders-offline.sh")
    if os.path.exists(wrapper):
        os.chmod(wrapper, 0o755)
    say(f"Folder:  {ROOT}\nGame:    {game}\nPython:  {sys.executable} ({sys.version.split()[0]})")
    if not LINUX:
        say("\nOn Windows, use Install.bat and the launcher instead.")
        return
    say(desktop_entry())
    say("\nLast step, in Steam: Marauders > Properties > General > Launch options, paste this line:\n\n"
        f'    "{wrapper}" %command%\n\n'
        "Then PLAY in Steam starts the offline mod (from Game Mode too), and the game folder goes back to stock when\n"
        "the game closes. To play the normal online game again, clear the launch option, or run\n"
        f'    python3 "{os.path.join(ROOT, "scripts", "pvemode.py")}" steam off')


def cmd_saves():
    current = chosen_save()
    rows = saves.listing()
    if not rows:
        say("No saves yet. PLAY makes one, or: pvemode.py new <name>")
    for s in rows:
        mark = "*" if s["id"] == current else " "
        if s.get("damaged"):
            say(f"{mark} {s['id']:<24} (can't read this save)")
        else:
            say(f"{mark} {s['id']:<24} {s['name']}  ·  {s['cash']:,} cash  ·  {s['items']} items")


def main(args):
    if not args:
        args = ["status"]
    cmd, rest = args[0], args[1:]
    if cmd == "steam-run":
        if rest[:1] == ["--"]:
            rest = rest[1:]
        return steam_run(rest)
    if cmd == "direct-run":
        return cmd_direct(rest)
    if cmd == "joiner-run":
        return cmd_joiner(rest)
    if cmd == "protons":
        return cmd_protons(rest)
    recover()
    if cmd == "install":
        return cmd_install()
    if cmd == "saves":
        return cmd_saves()
    if cmd == "use":
        ids = [s["id"] for s in saves.listing()]
        if not rest or rest[0] not in ids:
            sys.exit("use <save id>, one of: " + ", ".join(ids))
        with open(SAVE_SETTING, "w", encoding="utf-8") as f:
            f.write(rest[0] + "\n")
        return say(f"The next game plays '{rest[0]}'.")
    if cmd == "new":
        if not rest:
            sys.exit("new <name> [--gear] [--money] [--cheat] [--rows N]")
        rows = saves.STASH_H
        if "--rows" in rest:
            rows = int(rest[rest.index("--rows") + 1])
        cheat = "--cheat" in rest  # both: a packed stash and infinite money
        sid = saves.create(rest[0], cheat or "--gear" in rest, cheat or "--money" in rest, rows)
        with open(SAVE_SETTING, "w", encoding="utf-8") as f:
            f.write(sid + "\n")
        return say(f"Made '{sid}'; the next game plays it.")
    if cmd == "steam":
        if rest[:1] not in (["on"], ["off"]):
            return say("Steam launch option: " + setting(STEAM_SETTING, "on"))
        with open(STEAM_SETTING, "w", encoding="utf-8") as f:
            f.write(rest[0] + "\n")
        return say("PLAY in Steam now starts " + ("the offline mod." if rest[0] == "on" else "the stock online game."))
    game = read_game()
    if not is_game(game):
        sys.exit("No game folder set: run 'pvemode.py install' first.")
    folder = Folder(game)
    if cmd == "status":
        return say(f"Mode: {folder.mode()}")
    if cmd in ("offline", "online"):
        if game_running():
            sys.exit("Close the game first.")
        folder.offline() if cmd == "offline" else folder.online()
        return say(f"Mode: {cmd}")
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
