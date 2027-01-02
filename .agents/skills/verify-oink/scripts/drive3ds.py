#!/usr/bin/env python3
"""Drive the oink 3DS player in the Azahar emulator. Needs no packages.

  start [ARCHIVE...]   start the release .3dsx, with these .oink files on the SD card
  rows                 print the number of touch rows and their positions
  tap N [WAIT]         tap row N (from 1), then wait (0.6 s by default)
  touch X Y [WAIT]     touch the page at X, Y, in pixels of its 240x320 screen
  press BUTTON         press L, R, ZL, ZR, SELECT, or START
  expect N             exit 1 if the touch page does not have N rows
  snap NAME            save the two screens, upright, in the evidence folder
  sheet NAME SNAP...   join snapshots into one picture, four in a row
  saves                list the save files on the emulated SD card
  stop                 stop this emulator and delete its SD card

AZAHAR is the app to use: ~/Applications/Azahar.app on macOS, or the Azahar
AppImage on Linux. The emulator runs under a private home folder.
"""
import os, pathlib, random, shutil, signal, socket, struct, subprocess, sys, time, zlib

ROOT = pathlib.Path(__file__).resolve().parents[4]
RUN = ROOT / "target/verify-oink/3ds"
HOME, EVIDENCE, PID = RUN / "home", RUN / "evidence", RUN / "pid"
MAC = sys.platform == "darwin"
# Azahar keeps its files in the application support folder on macOS, and in
# the XDG folders elsewhere. The SD card sits under it either way.
DATA = HOME / ("Library/Application Support/Azahar" if MAC else ".local/share/azahar-emu")
CONF = HOME / ("Library/Application Support/Azahar/config" if MAC else ".config/azahar-emu")
SD = DATA / "sdmc/3ds/oink"
APP = pathlib.Path(os.environ.get("AZAHAR", "~/Applications/Azahar.app" if MAC else "~/Applications/Azahar.AppImage")).expanduser()
GAME = ROOT / "players/3ds/target/armv6k-nintendo-3ds/release/oink-3ds.3dsx"
CONFIG = """[Debugging]
enable_rpc_server=true
enable_rpc_server\\default=false

[Miscellaneous]
check_for_update_on_start=false
check_for_update_on_start\\default=false

[UI]
confirmClose=false
confirmClose\\default=false
firstStart=false
firstStart\\default=false
"""
SHOT, READ_SHOT, INPUT = 5, 6, 11
BUTTONS = {"SELECT": 1 << 2, "START": 1 << 3, "R": 1 << 8, "L": 1 << 9, "ZL": 1 << 14, "ZR": 1 << 15}
TOUCH = 1 << 2
WIDTH, HEIGHT = 400, 480
ROW_TOP, ROW_BOTTOM = 10, 276  # the rows of the touch page, in book coordinates
RULE = (0xC9, 0xC4, 0xBA)  # the dotted rule between two rows


def rpc(kind, data, timeout=5.0):
    """One request to the scripting server of Azahar."""
    request = random.getrandbits(32)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as link:
        link.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1 << 17)
        link.settimeout(timeout)
        link.sendto(struct.pack("<IIII", 2, request, kind, len(data)) + data, ("127.0.0.1", 45987))
        while True:
            reply = link.recv(1 << 16)
            if struct.unpack("<IIII", reply[:16])[1:3] == (request, kind):
                return reply[16:]


def screen():
    """Both screens at 1x as RGB bytes: the top one over the bottom one."""
    result, width, height, size = struct.unpack("<IIII", rpc(SHOT, struct.pack("<II", 1, 2), 10)[:16])
    if result or (width, height) != (WIDTH, HEIGHT):
        sys.exit(f"the screenshot failed: result {result}, size {width}x{height}")
    data = b""
    while len(data) < size:
        data += rpc(READ_SHOT, struct.pack("<II", len(data), min(size - len(data), 32752)))
    return data


def send(buttons=0, touch=None):
    x, y = touch or (0, 0)
    rpc(INPUT, struct.pack("<IIHHhh", buttons, TOUCH if touch else 0, x, y, 0, 0))


def is_rule(pixel):
    return all(abs(a - b) < 8 for a, b in zip(pixel, RULE))


def rows():
    """The centers of the touch rows, along the long side of the touch page:
    the ink of every row, from rule to rule. The page draws a dotted rule
    between two rows, so a page with ink has one row more than rules. The
    splash has no bar above the tabs, so it has no rows either."""
    data = screen()

    def pixel(x, y):
        at = ((480 - x) * WIDTH + 40 + y) * 3
        return data[at:at + 3]

    if not any(sum(is_rule(pixel(x, y)) for x in range(20, 215)) > 100 for y in (284, 285)):
        return []
    rule, ink = [], []
    # The raw screenshot lays the touch page sideways: its x runs down the
    # page and its y runs from the hinge back. A pixel of the page at (x, y)
    # sits at raw (40 + y, 480 - x). The rows read from x 12 to 226, clear
    # of the spine shade on the right.
    for along in range(ROW_BOTTOM + 2):
        line = [(x, pixel(x, along)) for x in range(12, 227)]
        rule_xs = [x for x, p in line if is_rule(p)]
        # A choice underline spans the label column only (16 to 214); a
        # dotted rule reaches past it, to the full width of the row.
        rule.append(len(rule_xs) > 30 and any(x >= 215 for x in rule_xs))
        ink.append(any(max(p) < 0x90 for _, p in line))
    rules, start = [], None
    for y, on in enumerate(rule + [False]):
        if on and start is None:
            start = y
        elif not on and start is not None:
            rules.append((start + y - 1) / 2)
            start = None
    found = []
    for top, bottom in zip([ROW_TOP] + rules, rules + [ROW_BOTTOM]):
        ys = [y for y in range(int(top), int(bottom) + 1) if y < len(ink) and ink[y]]
        if ys:
            found.append((ys[0] + ys[-1]) // 2)
    return found


def write_png(path, width, lines):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    head = struct.pack(">IIBBBBB", width, len(lines), 8, 2, 0, 0, 0)
    body = zlib.compress(b"".join(b"\0" + line for line in lines))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", body) + chunk(b"IEND", b""))


def read_png(path):
    """The lines of a picture that write_png wrote."""
    data, at, body, width = path.read_bytes(), 8, b"", 0
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        if kind == b"IHDR":
            width = struct.unpack(">I", data[at + 8:at + 12])[0]
        if kind == b"IDAT":
            body += data[at + 8:at + 8 + size]
        at += size + 12
    raw, step = zlib.decompress(body), width * 3 + 1
    return [raw[i + 1:i + step] for i in range(0, len(raw), step)]


def start(archives):
    if PID.exists():
        sys.exit("a run is open: stop it first")
    for path in (APP, GAME):
        if not path.exists():
            sys.exit(f"missing: {path}")
    CONF.mkdir(parents=True)
    (CONF / "qt-config.ini").write_text(CONFIG)
    SD.mkdir(parents=True)
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    for archive in archives:
        shutil.copy(archive, SD)
    # A copy in the private home gives the process a name that only this run has.
    game = HOME / "oink-3ds.3dsx"
    shutil.copy(GAME, game)
    if MAC:
        # Azahar stops at a dialog when its binary starts without `open`.
        subprocess.run(["open", "-n", "-g", "--env", f"HOME={HOME}", "-a", APP, "--args", game], check=True)
    else:
        # The AppImage reads the home and the XDG folders from the environment.
        subprocess.Popen([APP, game], env={**os.environ, "HOME": str(HOME),
                                           "XDG_DATA_HOME": str(HOME / ".local/share"),
                                           "XDG_CONFIG_HOME": str(HOME / ".config")},
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    PID.write_text(str(game))
    for _ in range(40):
        time.sleep(1)
        if not processes():
            continue
        try:
            if rows():
                return print("ready")
        except (OSError, struct.error):
            pass
    sys.exit(f"no library after 40 tries: read {DATA / 'log/azahar_log.txt'}")


def processes():
    """The processes of this run: the ones started on the game copy in the
    private home, which no other run and no user session names."""
    if not PID.exists():
        return []
    found = subprocess.run(["pgrep", "-f", PID.read_text()], capture_output=True, text=True).stdout.split()
    return [int(pid) for pid in found]


def stop():
    # A term first, so the app closes and the AppImage runtime unmounts,
    # then a kill for whatever is left.
    for sig in (signal.SIGTERM, signal.SIGKILL):
        for pid in processes():
            try:
                os.kill(pid, sig)
            except ProcessLookupError:
                pass
        for _ in range(10):
            if not processes():
                break
            time.sleep(0.1)
    if PID.exists():
        PID.unlink()
    shutil.rmtree(HOME, ignore_errors=True)


def tap(number, wait=0.6):
    found = rows()
    if not 1 <= number <= len(found):
        sys.exit(f"no row {number}: the touch page has {len(found)}")
    send(touch=(found[number - 1], 120))
    time.sleep(0.15)
    send()
    time.sleep(wait)


def touch(x, y, wait=0.6):
    send(touch=(int(y), 240 - int(x)))
    time.sleep(0.15)
    send()
    time.sleep(wait)


def press(button):
    send(buttons=BUTTONS[button.upper()])
    time.sleep(0.12)
    send()
    time.sleep(0.6)


def snap(name):
    data = screen()
    lines = [b"".join(data[(y * WIDTH + x) * 3:(y * WIDTH + x) * 3 + 3] for y in range(HEIGHT - 1, -1, -1))
             for x in range(WIDTH)]
    write_png(EVIDENCE / f"{name}.png", HEIGHT, lines)
    print(EVIDENCE / f"{name}.png")


def sheet(name, names):
    gap, out = b"\xff" * 30, []
    blank = [b"\xff" * HEIGHT * 3] * WIDTH
    for at in range(0, len(names), 4):
        pictures = [read_png(EVIDENCE / f"{n}.png") for n in names[at:at + 4]]
        pictures += [blank] * (min(4, len(names)) - len(pictures))
        out += [gap.join(line) for line in zip(*pictures)] + [b"\xff" * len(gap.join(p[0] for p in pictures))] * 10
    write_png(EVIDENCE / f"{name}.png", len(out[0]) // 3, out)
    print(EVIDENCE / f"{name}.png")


def main(args):
    if not args:
        sys.exit(__doc__)
    command, rest = args[0], args[1:]
    if command == "start":
        start(rest)
    elif command == "rows":
        found = rows()
        print(len(found), found)
    elif command == "tap":
        tap(int(rest[0]), *map(float, rest[1:2]))
    elif command == "touch":
        touch(*map(float, rest))
    elif command == "press":
        press(rest[0])
    elif command == "expect":
        count = len(rows())
        sys.exit(None if count == int(rest[0]) else f"expected {rest[0]} rows, found {count}")
    elif command == "snap":
        snap(rest[0])
    elif command == "sheet":
        sheet(rest[0], rest[1:])
    elif command == "saves":
        for path in sorted((SD / "saves").rglob("*")):
            if path.is_file():
                print(path.relative_to(SD))
    elif command == "stop":
        stop()
    else:
        sys.exit(__doc__)


main(sys.argv[1:])
