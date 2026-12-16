#!/usr/bin/env python3
"""Drive the oink 3DS player in the Azahar emulator. Needs no packages.

  start [ARCHIVE...]   start the release .3dsx, with these .oink files on the SD card
  rows                 print the number of touch rows and their positions
  tap N [WAIT]         tap row N (from 1), then wait (0.6 s by default)
  press BUTTON         press L, R, ZL, ZR, SELECT, or START
  expect N             exit 1 if the touch page does not have N rows
  snap NAME            save the two screens, upright, in the evidence folder
  sheet NAME SNAP...   join snapshots into one picture, four in a row
  saves                list the save files on the emulated SD card
  stop                 stop this emulator and delete its SD card

AZAHAR is the app to use, ~/Applications/Azahar.app by default.
"""
import os, pathlib, random, shutil, signal, socket, struct, subprocess, sys, time, zlib

ROOT = pathlib.Path(__file__).resolve().parents[4]
RUN = ROOT / "target/verify-oink/3ds"
HOME, EVIDENCE, PID = RUN / "home", RUN / "evidence", RUN / "pid"
DATA = HOME / "Library/Application Support/Azahar"
SD = DATA / "sdmc/3ds/oink"
APP = pathlib.Path(os.environ.get("AZAHAR", "~/Applications/Azahar.app")).expanduser()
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
ROW_COLOR = (0xD6, 0xD3, 0xCD)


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


def rows():
    """The centers of the touch rows, along the long side of the touch page."""
    data, found, start = screen(), [], None
    for along in range(321):
        at = ((240 + 229) * WIDTH + 40 + along) * 3
        row = along < 320 and all(abs(a - b) < 6 for a, b in zip(data[at:at + 3], ROW_COLOR))
        if row and start is None:
            start = along
        if not row and start is not None:
            if along - start > 8:
                found.append((start + along) // 2)
            start = None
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
    (DATA / "config").mkdir(parents=True)
    (DATA / "config/qt-config.ini").write_text(CONFIG)
    SD.mkdir(parents=True)
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    for archive in archives:
        shutil.copy(archive, SD)
    # A copy in the private home gives the process a name that only this run has.
    game = HOME / "oink-3ds.3dsx"
    shutil.copy(GAME, game)
    # Azahar stops at a dialog when its binary starts without `open`.
    subprocess.run(["open", "-n", "-g", "--env", f"HOME={HOME}", "-a", APP, "--args", game], check=True)
    for _ in range(40):
        time.sleep(1)
        found = subprocess.run(["pgrep", "-f", f"azahar {game}"], capture_output=True, text=True).stdout.split()
        if not found:
            continue
        PID.write_text(found[0])
        try:
            if rows():
                return print("ready")
        except (OSError, struct.error):
            pass
    sys.exit(f"no library after 40 tries: read {DATA / 'log/azahar_log.txt'}")


def stop():
    if PID.exists():
        try:
            os.kill(int(PID.read_text()), signal.SIGKILL)
        except ProcessLookupError:
            pass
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
