#!/usr/bin/env python3
# Author: Claude Opus 5.5, 02.12.2026 (CGBJ-087). GTA VI launcher for the `bazzite` branch of VIctory-xmem, on GTK 4 and
# libadwaita (python3-gobject); Russian and English, switched in the header bar.
#
# It runs in either of two places and finds out which by itself:
#   - in this repository (`bazzite-launcher/` beside `run.sh`): the game starts as `./run.sh play` with the settings the
#     window picks on the command line (they win over run.conf); the last game is read from `local/run/play-*.log`;
#   - beside a `play-xmem.sh` (the author's own test bench): the game starts through that script.
# The window shows the last game (frames a second in the world, how it ended: normal exit, crash with its address, hang,
# GPU failure; the range guard's verdict), a Play button, switches (mods/trainer, frame generation, more FPS, window) and
# an "advanced" group (console, output size, FSR 4 render scale, ray tracing, page moving, panel, range guard, your own
# VICTORY_X=value settings, the game folder). Everything is kept in ~/.config/gta6-launcher.json. The game runs in a
# terminal (Konsole, GNOME Console/Terminal or xterm), which prints the summary when it ends.
#
# The look: three pictures in launcher-assets/ beside this file (a coast at dusk, graphite grain, smoked glass; made for
# this launcher, nothing from the game). Without them the window is plain libadwaita.
#
# Command line: --summary (the last game as text, in --lang ru|en), --json, --selftest (build the window, show nothing).
# Claude Opus 5.5, CGBJ-106 (04.12): an advanced row for the evening-shadow tries of the c856029 build (VICTORY_THIN_ORDER,
# VICTORY_INDIRECT_ALONE, both; off by default, as play-xmem.sh's order/alone), and the GHST trainer's keys in its subtitle.
# Claude Opus 5.5, CGBJ-108 (04.12): an advanced row for the city-stutter A/B, beside play-xmem.sh only: DirectStorage on 8
# workers (play-xmem.sh dsw8) or the diagnostics build of the same version (play-xmem.sh diag); "Default" changes nothing.
# Claude Opus 5.5, CGBJ-112 (04.12): that row now leaves play-xmem.sh's new defaults on, or brings one back as before:
# 16 loading threads (dsw16), command buffers remade (keepold), the guards' lock alone at loading (streamold); diag stays.
# Claude Opus 5.5, CGBJ-113 (04.12): an advanced row "Свет (тест)" beside play-xmem.sh only: the light build's fixes for
# dark rooms and shining matte cloth together or one by one (play-xmem.sh light, lightfsr, lamps, keptdepth), or the
# main build with the light measured (lightprobe). "Default" changes nothing.
# Claude Fable 5.2, CGBJ-115 (04.12): the window is made plain (the tester: "в настройках я буквально теряюсь"). Four rows are
# always seen: Graphics (smooth / balanced / pretty: play-xmem.sh's detail presets), Night (the floor of the indirect
# light: play-xmem.sh night0|night1|night2), frame generation, the trainer. Everything else is inside one folded row
# "Для опытных". The rows of the tries that are settled are gone (More FPS, evening shadows, the micro-stutter items,
# the light test: the light fixes are play-xmem.sh's defaults now); play-xmem.sh still takes their options by hand.
# New inside the folded row: the shader translation fix of CGBJ-114 (play-xmem.sh wave) and "Замеры" (diag, lightprobe).
# A config saved before this scheme keeps only the language, the switches and the user's own settings (load_config).
# Claude Fable 5.2, CGBJ-118 (04.12): one more row inside "Для опытных", beside play-xmem.sh only: the three things
# new in CGBJ-118 (the frame generation's presenting thread, textures placed tightly, small send buffers) all on, or
# one of them or all as before (play-xmem.sh fgold, tightold, sendold).
# Claude Opus 5.5, CGBJ-119 (05.12): one more row beside it: the shaders of CGBJ-119 (records' places and ranges, on by
# default in play-xmem.sh) or as before (play-xmem.sh recordold).
# Claude Opus 5.5, CGBJ-120 (05.12): a row "Резкость FSR" after the picture's sharpness, with any launch: the FSR
# upscaler's own sharpening (VICTORY_FSR_SHARPNESS), which the title leaves off; the first choice changes nothing.
# Claude Opus 5.5, CGBJ-123 (05.12): one more row beside CGBJ-119's: the submissions' parts in one call to the queue
# (on by default in play-xmem.sh), or as before (play-xmem.sh partsold).
# Exit code 3: no GTK 4 / libadwaita.
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
from datetime import datetime
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
CONFIG = Path.home() / ".config" / "gta6-launcher.json"
SETTING = re.compile(r"^(VICTORY|SCARLETT)_[A-Z0-9_]+=[a-zA-Z0-9_.,@+-]+$")

# ---------------------------------------------------------------- texts

T = {
    "ru": {
        "subtitle": "xmem · Bazzite", "build": "Сборка {b}", "last": "Последняя игра", "none": "Игр ещё не было",
        "fps_world": "FPS в мире", "range": "от {a} до {b} FPS", "shown": ", с генерацией кадров ~{n} на экране",
        "guard": "Сторож списков: {v}", "guard_ok": "всё цело", "guard_bad": "нашёл порчу — смотри лог",
        "play": "Играть", "running": "Игра уже запущена",
        "options": "Настройки", "options_desc": "Запоминаются. Остальное менять не обязательно",
        "quality": "Графика",
        "quality_sub": "Плавно — меньше рывков в городе, но дальние объекты и тени проще. Красиво — как было раньше, "
                       "но медленнее",
        "q_smooth": "Плавно", "q_balanced": "Баланс", "q_pretty": "Красиво",
        "night": "Ночь", "night_sub": "Подсветка тёмных мест ночью. День не меняется",
        "n_game": "Как в игре", "n_brighter": "Светлее", "n_mid": "Ещё светлее", "n_much": "Намного светлее",
        "measure": "Замер рывков (один заезд)",
        "measure_sub": "Включите, нажмите «Играть» и покатайтесь по городу 5–7 минут. Пишет, чем занята игра "
                       "во время рывков; игра при этом чуть медленнее. Выключится сам",
        "pace": "Ритм кадров (опыт)",
        "pace_sub": "Ровные 30 кадров в мире, как на консоли; с генерацией на экране 60. В игре ещё не проверено",
        "pace_30": "Ровные 30",
        "blocks": "Запас памяти кадра",
        "blocks_sub": "Игре дано 96 блоков вместо её 32, чтобы запись кадра не ждала видеокарту (рывки в городе). "
                      "Если игра с этим не запускается или вылетает, поставьте «Как в игре»",
        "blocks_96": "Увеличенный (96)", "blocks_32": "Как в игре (32)",
        "new118": "Новое в сборке CGBJ-118",
        "new118_sub": "Три новинки: генерация кадров больше не теряет кадры игры, текстуры занимают меньше памяти "
                      "карты, буферы отправки тоже. Если стало хуже, верните одну как было и скажите, что помогло",
        "n118_all": "Всё включено", "n118_fg": "Показ кадров как раньше", "n118_tex": "Текстуры как раньше",
        "n118_send": "Буферы как раньше", "n118_none": "Всё как раньше",
        "new119": "Новое в сборке CGBJ-119",
        "new119_sub": "Шейдеры быстрее находят текстуры и буферы (около +4 % кадров в замере). Если появились "
                      "неправильные текстуры или мусор на экране, поставьте «Шейдеры как раньше» и скажите",
        "n119_all": "Всё включено", "n119_record": "Шейдеры как раньше",
        "new123": "Новое в сборке CGBJ-123",
        "new123_sub": "Работа кадра уходит в видеокарту меньшим числом вызовов: при подгрузке текстур меньше "
                      "ожидания, ровнее кадры. Если появились мусор или мерцание, поставьте «Как раньше» и скажите",
        "n123_on": "Включено", "n123_old": "Как раньше",
        "trainer": "Трейнер и моды",
        "trainer_sub": "Трейнер GHST: меню F4; F7 снять розыск, F8 никогда не разыскивают, F9 бессмертие, "
                       "Shift+F10 оружие, Shift+F11 машина",
        "fg": "Генерация кадров", "fg_sub": "Вдвое больше кадров на экране. Выключите, если при езде двоится картинка",
        "window": "В окне", "window_sub": "Вместо полного экрана",
        "advanced": "Для опытных", "advanced_desc": "Обычно трогать не нужно. «По умолчанию» ничего не меняет",
        "default": "По умолчанию", "on": "Вкл", "off": "Выкл",
        "console": "Консоль", "output": "Разрешение вывода", "scale": "Чёткость картинки",
        "scale_sub": "Меньше — быстрее, больше — чётче",
        "sharp": "Резкость FSR", "sharp_sub": "Дополнительная резкость после FSR. В игре выключена; на FPS не влияет",
        "sh_off": "Как в игре (выкл.)", "sh_soft": "Слабая", "sh_mid": "Средняя", "sh_strong": "Сильная",
        "rt": "Трассировка лучей", "rt_sub": "Пока сыровата: мерцают тени",
        "wave": "Исправление шейдеров (тест)",
        "wave_sub": "Против тёмных полос на стёклах. Первый запуск с ним дольше минут на десять; в игре ещё не проверено",
        "diag": "Замеры", "diag_sub": "Для поиска причин, не для игры: один заезд, потом верните «Выкл»",
        "dg_stutter": "Замер рывков", "dg_light": "Замер света",
        "sync": "Синхронизация Wine", "sync_default": "FSync (по умолчанию)",
        "pages": "Память игры на видеокарте",
        "pages_sub": "«Вся» может прибавить FPS, но может мерцать",
        "pg_all": "Вся (опыт)",
        "panel": "Панель производительности (F3)", "panel_full": "Полная", "panel_compact": "Компактная",
        "panel_fps": "Только FPS", "guard_row": "Сторож списков", "guard_row_sub": "Пишет в лог, если портится список памяти игры (зависание в погоне, xmem #57)",
        "extra": "Свои настройки", "extra_hint": "VICTORY_X=значение через пробел", "extra_bad": "Не подходит: {s}",
        "game_dir": "Папка с игрой", "game_dir_none": "Не выбрана", "choose": "Выбрать…", "reset": "Сбросить настройки",
        "logs": "Логи", "log_last": "Лог последней игры", "log_last_sub": "В текстовом редакторе",
        "logs_dir": "Папка с логами", "logs_dir_sub": "Все запуски",
        "no_backend": "Не найден ни run.sh, ни play-xmem.sh рядом с лаунчером.",
        "end_ok": "Обычный выход", "end_running": "Идёт сейчас",
        "end_hang": "Зависание: кадры встали, игра остановилась сама",
        "end_crash": "Вылет: {code} в {where}", "end_gpu": "Сбой видеокарты (device removed)",
        "end_other": "Закрыта с кодом {code}", "h": "{h} ч {m} мин", "m": "{m} мин {s} с",
        "s_last": "Последняя игра", "s_end": "Чем закончилась", "s_fps": "FPS в мире: в среднем {f} (от {a} до {b})",
        "s_shown": ", с генерацией кадров на экране ~{n}", "s_log": "Лог", "s_build": "Сборка",
        "result": "Итог", "close": "Enter — закрыть это окно",
        "variant": "Сборка", "variant_main": "Основная", "variant_test": "Тестовая (эксперименты)",
        "variant_sub": "Тестовая — своя копия сборки, кэша и сейвов; что в ней пробуем — в play-xmem-test.sh",
        "test_badge": "ТЕСТ",
    },
    "en": {
        "subtitle": "xmem · Bazzite", "build": "Build {b}", "last": "Last game", "none": "No games yet",
        "fps_world": "FPS in the world", "range": "{a} to {b} FPS", "shown": ", ~{n} shown with frame generation",
        "guard": "Range guard: {v}", "guard_ok": "all whole", "guard_bad": "found damage, see the log",
        "play": "Play", "running": "The game is running",
        "options": "Settings", "options_desc": "Kept for next time. The rest need not be changed",
        "quality": "Graphics",
        "quality_sub": "Smooth: less stutter in the city, simpler distant objects and shadows. Pretty: as it was before, "
                       "but slower",
        "q_smooth": "Smooth", "q_balanced": "Balanced", "q_pretty": "Pretty",
        "night": "Night", "night_sub": "Lifts the dark places at night. The day stays as it is",
        "n_game": "As the game has it", "n_brighter": "Brighter", "n_mid": "Brighter still", "n_much": "Much brighter",
        "measure": "Stutter measured (one run)",
        "measure_sub": "Turn it on, press Play and drive around the city for 5 to 7 minutes. Writes what the game "
                       "is busy with during stutters; the game is a little slower meanwhile. Turns itself off",
        "pace": "Frame pace (a try)",
        "pace_sub": "30 even frames a second in the world, as on the console; 60 shown with frame generation. "
                    "Not yet checked in the game",
        "pace_30": "Even 30",
        "blocks": "Frame memory reserve",
        "blocks_sub": "The game is given 96 blocks in place of its 32, so that recording a frame does not wait for "
                      "the card (stutter in the city). If the game does not start or crashes with it, pick “As in the game”",
        "blocks_96": "Larger (96)", "blocks_32": "As in the game (32)",
        "new118": "New in build CGBJ-118",
        "new118_sub": "Three things: frame generation no longer loses the game's frames, textures take less of the "
                      "card's memory, and so do the send buffers. If something got worse, put one back and say which helped",
        "n118_all": "All on", "n118_fg": "Frame showing as before", "n118_tex": "Textures as before",
        "n118_send": "Buffers as before", "n118_none": "All as before",
        "new119": "New in build CGBJ-119",
        "new119_sub": "Shaders find textures and buffers faster (about +4 % frames in the bench). If wrong textures "
                      "or garbage show up, pick “Shaders as before” and say so",
        "n119_all": "All on", "n119_record": "Shaders as before",
        "new123": "New in build CGBJ-123",
        "new123_sub": "The frame's work goes to the graphics card in fewer calls: less waiting while textures "
                      "stream in, steadier frames. If garbage or flicker shows up, pick “As before” and say so",
        "n123_on": "On", "n123_old": "As before",
        "trainer": "Trainer and mods",
        "trainer_sub": "The GHST trainer: menu on F4; F7 clear wanted level, F8 never wanted, "
                       "F9 invincible, Shift+F10 weapons, Shift+F11 vehicle",
        "fg": "Frame generation", "fg_sub": "Twice the frames on screen. Turn it off if edges double while driving",
        "window": "Windowed", "window_sub": "Instead of full screen",
        "advanced": "Advanced", "advanced_desc": "Usually left alone. “Default” changes nothing",
        "default": "Default", "on": "On", "off": "Off",
        "console": "Console", "output": "Output size", "scale": "Picture sharpness",
        "scale_sub": "Lower is faster, higher is sharper",
        "sharp": "FSR sharpening", "sharp_sub": "Sharpening after FSR. The game leaves it off; no cost in FPS",
        "sh_off": "As in the game (off)", "sh_soft": "Light", "sh_mid": "Medium", "sh_strong": "Strong",
        "rt": "Ray tracing", "rt_sub": "Still rough: shadows flicker",
        "wave": "Shader fix (test)",
        "wave_sub": "Against dark bands on window glass. The first run with it takes about ten minutes longer; not yet "
                    "checked in the game",
        "diag": "Measurements", "diag_sub": "For finding causes, not for playing: one run, then back to “Off”",
        "dg_stutter": "Stutter measured", "dg_light": "Light measured",
        "sync": "Wine synchronization", "sync_default": "FSync (default)",
        "pages": "Game memory on the card",
        "pages_sub": "“All” may add FPS, but may flicker",
        "pg_all": "All (a try)",
        "panel": "Performance panel (F3)", "panel_full": "Full", "panel_compact": "Compact",
        "panel_fps": "FPS only", "guard_row": "Range guard", "guard_row_sub": "Logs it when the game's memory list gets damaged (the chase hang, xmem #57)",
        "extra": "Your own settings", "extra_hint": "VICTORY_X=value, space-separated", "extra_bad": "Not valid: {s}",
        "game_dir": "Game folder", "game_dir_none": "Not chosen", "choose": "Choose…", "reset": "Reset settings",
        "logs": "Logs", "log_last": "Last game's log", "log_last_sub": "In a text editor",
        "logs_dir": "Log folder", "logs_dir_sub": "Every run",
        "no_backend": "Neither run.sh nor play-xmem.sh found beside the launcher.",
        "end_ok": "Normal exit", "end_running": "Running now",
        "end_hang": "Hang: frames stopped, the game stopped itself",
        "end_crash": "Crash: {code} at {where}", "end_gpu": "GPU failure (device removed)",
        "end_other": "Closed with code {code}", "h": "{h} h {m} min", "m": "{m} min {s} s",
        "s_last": "Last game", "s_end": "How it ended", "s_fps": "FPS in the world: median {f} ({a} to {b})",
        "s_shown": ", ~{n} shown with frame generation", "s_log": "Log", "s_build": "Build",
        "result": "Result", "close": "Enter closes this window",
        "variant": "Build", "variant_main": "Main", "variant_test": "Test (experiments)",
        "variant_sub": "Test: its own copy of the build, cache and saves; what it tries is in play-xmem-test.sh",
        "test_badge": "TEST",
    },
}


# Claude Fable 5.2, CGBJ-115: the window's rows are new. A config saved before this scheme (no "scheme": 115) keeps the
# language, the switches (trainer, frame generation, window, range guard), the user's own settings and the build
# variant; every other choice goes back to the default once (the rows it was made in are gone or mean something else:
# "More FPS" is the Graphics row now, the light fixes are defaults). Every save stamps the scheme.
# Claude Fable 5.2, CGBJ-116: the rows are those of 115 with one more level in the night row, between "brighter" and
# "much brighter" (the tester asked for it, 04.12 18:51). A config of scheme 115 keeps every choice; the night goes to the
# new level once, whatever it was (he had tried both of its neighbours).
SCHEME = 116
KEPT = ("lang", "trainer", "fg", "window", "guard", "extra", "variant")
NIGHT_BETWEEN = 2


def load_config() -> dict:
    try:
        cfg = json.loads(CONFIG.read_text())
    except (OSError, ValueError):
        return {}
    if not isinstance(cfg, dict):
        return {}
    if cfg.get("scheme") == 115:
        cfg["night"] = NIGHT_BETWEEN
        cfg.pop("measure", None)
        save_config(cfg)
    elif cfg.get("scheme") != SCHEME:
        cfg = {k: cfg[k] for k in KEPT if k in cfg}
        save_config(cfg)
    return cfg


def save_config(cfg: dict) -> None:
    cfg["scheme"] = SCHEME
    try:
        CONFIG.parent.mkdir(parents=True, exist_ok=True)
        CONFIG.write_text(json.dumps(cfg, ensure_ascii=False, indent=1))
    except OSError:
        pass


def default_lang() -> str:
    return "ru" if os.environ.get("LANG", "").startswith("ru") else "en"


# ---------------------------------------------------------------- where it runs

def backend() -> tuple[str | None, Path]:
    if (HERE / "play-xmem.sh").exists():
        return "bench", HERE
    for root in (HERE.parent, HERE):
        if (root / "run.sh").exists():
            return "runsh", root
    return None, HERE


KIND, ROOT = backend()


def run_conf_game() -> Path | None:
    try:
        for line in (ROOT / "run.conf").read_text().splitlines():
            m = re.match(r"\s*GAME=(.+)", line)
            if m:
                return Path(m.group(1).strip().strip("\"'"))
    except OSError:
        pass
    return None


def set_run_conf_game(path: str) -> None:
    conf = ROOT / "run.conf"
    try:
        text = conf.read_text()
    except OSError:
        text = ""
    line = f"GAME={shlex.quote(path)}"
    text = re.sub(r"(?m)^\s*GAME=.*$", line, text) if re.search(r"(?m)^\s*GAME=", text) else f"{line}\n{text}"
    conf.write_text(text)


def game_dir() -> Path | None:
    if KIND == "bench":
        return ROOT.parent / "Game"
    return run_conf_game()


def build_id() -> str:
    if KIND == "bench":
        try:
            payload = "xmemtest" if VARIANT["test"] else "xmem"
            for line in (ROOT / "amd-payloads" / payload / "provenance.txt").read_text().splitlines():
                if line.startswith("source_revision="):
                    return line.split("=", 1)[1].split()[0]
        except OSError:
            return "?"
    try:
        return subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"],
                              capture_output=True, text=True, timeout=5).stdout.strip() or "?"
    except (OSError, subprocess.SubprocessError):
        return "?"


def game_running() -> bool:
    return subprocess.run(["pgrep", "-f", "[v]ictory.exe run"], capture_output=True).returncode == 0


def has_test() -> bool:
    """A test variant beside the main one (the author's bench: play-xmem-test.sh and its own payload)."""
    return KIND == "bench" and (ROOT / "play-xmem-test.sh").exists()


VARIANT = {"test": False}


# ---------------------------------------------------------------- the last game

def last_game() -> dict:
    """The last game's log and what is known around it."""
    if KIND == "bench":
        runs = ROOT / "runs"

        # The main line also counts the games of a test variant it was promoted from (same saves).
        if VARIANT["test"]:
            scripts, profiles = ("(play-xmem-test.sh)",), ("xmemtest",)
        else:
            scripts, profiles = ("(play-xmem.sh)", "(play-xmem-test.sh)"), ("xmem", "xmemtest")

        def played(d: Path) -> bool:
            s = d / "settings.txt"
            return s.exists() and any(x in s.read_text(errors="replace") for x in scripts)

        found = [d for p in profiles for d in runs.glob(f"2*-game-amd-{p}-*")]
        games = sorted((d for d in found
                        if d.is_dir() and (d / "run.log").exists() and played(d)), key=lambda d: d.name)
        if not games:
            return {"kind": "none", "logs": str(runs)}
        run = games[-1]
        result = (run / "result.txt").read_text(errors="replace") if (run / "result.txt").exists() else ""
        m = re.match(r"(\d{8})-(\d{6})", run.name)
        started = datetime.strptime(m.group(1) + m.group(2), "%Y%m%d%H%M%S") if m else None
        e = re.search(r"elapsed_s=([\d.]+)", result)
        c = re.search(r"exit=(-?\d+)", result)
        info = analyse(run / "run.log", started, float(e.group(1)) if e else None,
                       c.group(1) if c else None, running=not result, logs=runs)
        # (CGBJ-117) The build that game ran, from its own settings: the payload beside us may be a newer one.
        b = re.search(r"^source_revision=(\S+)", (run / "settings.txt").read_text(errors="replace"), re.M)
        return {**info, "build": b.group(1)} if b else info
    if KIND == "runsh":
        logs = ROOT / "local" / "run"
        plays = sorted(logs.glob("play-*.log"))
        if not plays:
            return {"kind": "none", "logs": str(logs)}
        log = plays[-1]
        m = re.search(r"(\d{8})-(\d{6})", log.name)
        started = datetime.strptime(m.group(1) + m.group(2), "%Y%m%d%H%M%S") if m else None
        stamps = re.findall(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)", log.read_text(errors="replace"), re.M)
        seconds = None
        if len(stamps) >= 2:
            t = [datetime.fromisoformat(s) for s in (stamps[0], stamps[-1])]
            seconds = (t[1] - t[0]).total_seconds()
        return analyse(log, started, seconds, None, running=game_running(), logs=logs)
    return {"kind": "none", "logs": str(ROOT)}


def analyse(log: Path, started, seconds, code, running: bool, logs: Path) -> dict:
    text = log.read_text(errors="replace")
    real, shown = [], []
    for line in text.splitlines():
        if " stats: frame fps=" in line:
            f = re.search(r"fps=([\d.]+)", line)
            d = re.search(r"draws=([\d.]+)", line)
            if f and d and float(d.group(1)) >= 1500 and float(f.group(1)) < 95:
                real.append(float(f.group(1)))
        elif "frames a second real=" in line:
            r = re.search(r"real=([\d.]+)", line)
            s = re.search(r"shown=([\d.]+)", line)
            if r and s and 5 < float(r.group(1)) < 95:
                shown.append(float(s.group(1)))
    crash = re.search(r"unhandled exception (0x[0-9a-fA-F]+) at (\S+?)(?: \(([^)]*)\))?\n", text)
    if running:
        kind, extra = "running", {}
    elif "hang watch: no frame begun" in text:
        kind, extra = "hang", {}
    elif crash:
        where = re.sub(r"victory-image-[0-9a-f]+\.dll", "game", crash.group(2))
        kind, extra = "crash", {"code": crash.group(1), "where": where, "detail": crash.group(3) or ""}
    elif re.search(r"device removed|DEVICE_REMOVED|0x887a0005", text, re.I):
        kind, extra = "gpu", {}
    elif "title suspended; ending the title" in text or "title exited with" in text or code in (None, "0"):
        kind, extra = "ok", {}
    else:
        kind, extra = "other", {"code": code}
    guard_on = "range guard: on" in text
    guard_bad = "range allocator lists are damaged" in text or "range allocator ring is damaged" in text
    return {
        "kind": kind, **extra,
        "started": started.strftime("%d.%m %H:%M") if started else None, "seconds": seconds,
        "fps": round(median(real)) if real else None, "fps_min": round(min(real)) if real else None,
        "fps_max": round(max(real)) if real else None, "fps_shown": round(median(shown)) if shown else None,
        "guard": ("bad" if guard_bad else "ok") if guard_on else None, "log": str(log), "logs": str(logs),
    }


def duration(t: dict, seconds) -> str:
    if not seconds:
        return "—"
    s = int(seconds)
    return t["h"].format(h=s // 3600, m=s % 3600 // 60) if s >= 3600 else t["m"].format(m=s // 60, s=s % 60)


def ending(t: dict, info: dict) -> str:
    k = info.get("kind")
    if k == "crash":
        e = t["end_crash"].format(code=info["code"], where=info["where"])
        return e + (f" ({info['detail']})" if info.get("detail") else "")
    if k == "other":
        return t["end_other"].format(code=info.get("code") or "?")
    return t.get(f"end_{k}", "?")


def summary_text(lang: str) -> str:
    t = T[lang]
    info = last_game()
    if info["kind"] == "none":
        return t["none"]
    lines = [f"{t['s_last']}: {info.get('started') or '?'}, {duration(t, info.get('seconds'))}",
             f"{t['s_end']}: {ending(t, info)}"]
    if info.get("fps"):
        line = t["s_fps"].format(f=info["fps"], a=info["fps_min"], b=info["fps_max"])
        if info.get("fps_shown"):
            line += t["s_shown"].format(n=info["fps_shown"])
        lines.append(line)
    if info.get("guard"):
        lines.append(t["guard"].format(v=t["guard_ok"] if info["guard"] == "ok" else t["guard_bad"]))
    lines += [f"{t['s_build']}: {info.get('build') or build_id()}", f"{t['s_log']}: {info['log']}"]
    return "\n".join(lines)


# ---------------------------------------------------------------- what Play runs

# CGBJ-115: the rows always seen. key, title key, subtitle key, default index, choices: (label key, play-xmem.sh's
# option, the same as settings for run.sh). The settings are those of play-xmem.sh's detail presets (upstream's
# run.low.conf and run.medium.conf without their FSR and ray-tracing lines).
QUALITY = [
    ("q_smooth", "smooth", [
        "VICTORY_LOD_SCALE=0.10", "VICTORY_SMALL_CULL=12.0", "VICTORY_VEHICLE_LOD_BIAS=2.5", "VICTORY_LOW_SHADOWS=768",
        "VICTORY_SHADOW_CASCADES=1", "VICTORY_SHADOW_DIST=low", "VICTORY_GRASS_SHADOWS=0", "VICTORY_SHADOW_EXTRAS=0",
        "VICTORY_LOW_VOLUMETRIC=1", "VICTORY_VOLUMETRIC_QUALITY=1", "VICTORY_TREE_QUALITY=1", "VICTORY_TREE_TESS=0",
        "VICTORY_FOLIAGE_TIER=0", "VICTORY_TESS_LOW=1", "VICTORY_ITER_TIER=0", "VICTORY_WORLD_DIST_SCALE=0.35"]),
    ("q_balanced", "balanced", [
        "VICTORY_LOD_SCALE=0.35", "VICTORY_SMALL_CULL=5.0", "VICTORY_VEHICLE_LOD_BIAS=1.5", "VICTORY_LOW_SHADOWS=1024",
        "VICTORY_SHADOW_CASCADES=2", "VICTORY_LOW_VOLUMETRIC=1", "VICTORY_VOLUMETRIC_QUALITY=2",
        "VICTORY_TREE_QUALITY=2", "VICTORY_WORLD_DIST_SCALE=0.45"]),
    ("q_pretty", "pretty", ["VICTORY_LOD_SCALE=0.7"]),
]
# The night's floor is our build's (VICTORY_AMBIENT_NIGHT, CGBJ-115): beside play-xmem.sh only.
# (CGBJ-116) Four levels; the one between is the default.
NIGHT = [("n_game", "night0", []), ("n_brighter", "night1", []), ("n_mid", "nightmid", []), ("n_much", "night2", [])]
MAIN = [("quality", "quality", "quality_sub", 0, QUALITY), ("night", "night", "night_sub", NIGHT_BETWEEN, NIGHT)]
MAIN_SWITCHES = [("fg", True), ("trainer", True)]
# (CGBJ-116) One measured run for the micro-freezes (play-xmem.sh profile): a switch among the rows always seen, beside
# play-xmem.sh only, that Play turns off again once it has started the game with it.
MEASURE = "measure"

# Inside "Для опытных". key, title key, subtitle key, choices: (label key or literal, settings); index 0 changes
# nothing. "play:<option>" is an option of play-xmem.sh itself, so such rows are shown beside it only.
ADVANCED = [
    ("console", "console", None, [("default", []), ("Series X", ["CONSOLE=series-x"]), ("Series S", ["CONSOLE=series-s"])]),
    ("scale", "scale", "scale_sub", [("default", [])] + [(f"{round(v * 100)}%", ["VICTORY_FSR_HOST=1", f"VICTORY_FFX_SCALE={v}"])
                                                          for v in (0.5, 0.67, 0.75, 1.0)]),
    # CGBJ-120: the FSR upscaler's own sharpening, off in the title.
    ("sharp", "sharp", "sharp_sub", [("sh_off", []), ("sh_soft", ["VICTORY_FSR_SHARPNESS=0.3"]),
                                     ("sh_mid", ["VICTORY_FSR_SHARPNESS=0.6"]), ("sh_strong", ["VICTORY_FSR_SHARPNESS=1"])]),
    ("output", "output", None, [("default", [])] + [(s, [f"VICTORY_OUTPUT={s}"]) for s in
                                                    ("1280x720", "1920x1080", "2560x1440", "3840x2160")]),
    ("rt", "rt", "rt_sub", [("default", []), ("off", ["VICTORY_BVH_BUILDER=0"]), ("on", ["VICTORY_BVH_BUILDER=1"])]),
    # CGBJ-115: the shader translation fix of CGBJ-114, from its own build (play-xmem.sh wave).
    ("wave", "wave", "wave_sub", [("off", []), ("on", ["play:wave"])]),
    ("pages", "pages", "pages_sub", [("default", []), ("off", ["VICTORY_PAGES=0"]), ("pg_all", ["VICTORY_PAGES=1"])]),
    ("sync", "sync", None, [("sync_default", []), ("NTSync", ["play:ntsync"])]),
    ("panel", "panel", None, [("default", []), ("panel_full", ["VICTORY_PANEL=full"]),
                              ("panel_compact", ["VICTORY_PANEL=compact"]), ("panel_fps", ["VICTORY_PANEL=fps"]),
                              ("off", ["VICTORY_PANEL=off"])]),
    # CGBJ-108/113: the diagnostics build of the same version, or the main one with the light measured; after `wave`,
    # so that the diagnostics build is the one that runs when both are picked.
    ("diag", "diag", "diag_sub", [("off", []), ("dg_stutter", ["play:diag"]), ("dg_light", ["play:lightprobe"])]),
    # CGBJ-116: the title's own frame interval (play-xmem.sh pace30).
    ("pace", "pace", "pace_sub", [("default", []), ("pace_30", ["play:pace30"])]),
    # CGBJ-117: the title's own 32 blocks of frame memory in place of the 96 play-xmem.sh gives it (blocks32).
    ("blocks", "blocks", "blocks_sub", [("blocks_96", []), ("blocks_32", ["play:blocks32"])]),
    # CGBJ-118: its three defaults of play-xmem.sh, all on, or one or all of them as before (fgold, tightold, sendold).
    ("new118", "new118", "new118_sub", [("n118_all", []), ("n118_fg", ["play:fgold"]), ("n118_tex", ["play:tightold"]),
                                        ("n118_send", ["play:sendold"]),
                                        ("n118_none", ["play:fgold", "play:tightold", "play:sendold"])]),
    # CGBJ-119: the shaders read the records' places and ranges (play-xmem.sh's default), or as before (recordold).
    ("new119", "new119", "new119_sub", [("n119_all", []), ("n119_record", ["play:recordold"])]),
    # CGBJ-123: a submission's parts in one call to the queue (play-xmem.sh's default), or as before (partsold).
    ("new123", "new123", "new123_sub", [("n123_on", []), ("n123_old", ["play:partsold"])]),
]
BENCH_ONLY = {"wave", "sync", "diag", "pace", "blocks", "new118", "new119", "new123"}
ADVANCED_SWITCHES = [("window", False), ("guard", True)]


def picked(cfg: dict, key: str, default: int, choices: list) -> int:
    """The index chosen for a row, within its choices."""
    try:
        i = int(cfg.get(key, default))
    except (TypeError, ValueError):
        return default
    return i if 0 <= i < len(choices) else default


def command(cfg: dict) -> list[str]:
    """The command Play runs, from the settings in `cfg`."""
    sw = {k: bool(cfg.get(k, d)) for k, d in MAIN_SWITCHES + ADVANCED_SWITCHES}
    main = {key: choices[picked(cfg, key, default, choices)] for key, _t, _s, default, choices in MAIN}
    settings: list[str] = []
    for key, _t, _s, choices in ADVANCED:
        if KIND == "bench" and key == "console":
            continue
        if KIND != "bench" and key in BENCH_ONLY:
            continue
        settings += choices[picked(cfg, key, 0, choices)][1]
    extra = [s for s in str(cfg.get("extra", "")).split() if SETTING.match(s)]
    if KIND == "bench":
        opts = [main["quality"][1], main["night"][1]]
        opts += [o for k, o in (("trainer", "notrainer"), ("fg", "nofg"), ("guard", "noguard")) if not sw[k]]
        if sw["window"]:
            opts.append("window")
        opts += [s.removeprefix("play:") for s in settings if s.startswith("play:")]
        if cfg.get(MEASURE):
            opts.append("profile")
        # play-xmem.sh takes VICTORY_X=value itself (console fixed to Series X there).
        script = "play-xmem-test.sh" if VARIANT["test"] and has_test() else "play-xmem.sh"
        return [str(ROOT / script), *opts, *[s for s in settings if s.startswith("VICTORY_")], *extra]
    args = []
    args.append("VICTORY_MODS=1" if sw["trainer"] else "VICTORY_MODS=0")
    args += (["VICTORY_FRAMEGEN=1", "VICTORY_FRAMEGEN_DIRECT=1", "VICTORY_FSR_HOST=1"] if sw["fg"] else ["VICTORY_FRAMEGEN=0"])
    args += main["quality"][2]
    args.append("VICTORY_FULLSCREEN=0" if sw["window"] else "VICTORY_FULLSCREEN=1")
    args.append("VICTORY_RANGE_GUARD=1" if sw["guard"] else "VICTORY_RANGE_GUARD=0")
    return [str(ROOT / "run.sh"), "play", *args, *[s for s in settings if not s.startswith("play:")], *extra]


def terminal(script: str) -> list[str]:
    for name, args in (("konsole", ["--title", "GTA VI", "-e"]), ("kgx", ["--title", "GTA VI", "-e"]),
                       ("gnome-terminal", ["--title", "GTA VI", "--"]), ("xterm", ["-T", "GTA VI", "-e"])):
        if shutil.which(name):
            return [name, *args, "bash", "-c", script]
    return ["bash", "-c", script]


# ---------------------------------------------------------------- the window

def window_main(selftest: bool) -> int:
    try:
        import gi

        gi.require_version("Gtk", "4.0")
        gi.require_version("Adw", "1")
        from gi.repository import Adw, Gdk, Gio, GLib, Gtk
    except (ImportError, ValueError):
        return 3

    css = b"""
    .hero { padding: 14px 22px 4px 22px; }
    .hero-title { font-size: 26pt; font-weight: 800; letter-spacing: 1px; }
    .hero-sub { opacity: 0.7; }
    .fps-big { font-size: 34pt; font-weight: 800; }
    .fps-unit { opacity: 0.6; font-weight: 600; }
    .status-ok { color: @success_color; font-weight: 700; }
    .status-bad { color: @error_color; font-weight: 700; }
    .status-warn { color: @warning_color; font-weight: 700; }
    .card-pad { padding: 14px 18px; }
    .play { font-size: 15pt; font-weight: 800; padding: 10px 56px; color: white;
            background-image: linear-gradient(120deg, #ff3d8b, #ff7a3d); box-shadow: 0 4px 14px alpha(#ff3d8b, 0.35); }
    .play:hover { background-image: linear-gradient(120deg, #ff5a9d, #ff9157); }
    .play:disabled { background-image: none; background-color: alpha(white, 0.08); color: alpha(white, 0.4); box-shadow: none; }
    """
    # (Claude Opus 5.5, CGBJ-094.) The pictures in launcher-assets/ beside this file (made for this launcher, not taken
    # from the game): a coast at dusk behind the whole window, fixed while the page scrolls, with the sky behind the
    # title, the shore and palms showing through the space under it and the dark water under the controls; graphite
    # grain under the lists and smoked glass under the last game. Without them, or with GTA6_LAUNCHER_PLAIN=1, the
    # window keeps the plain libadwaita look.
    pics = {key: HERE / "launcher-assets" / name for key, name in
            (("@BG@", "coastal-dusk.jpg"), ("@GRAIN@", "graphite.png"), ("@GLASS@", "smoked-glass.png"))}
    art = all(p.is_file() for p in pics.values()) and os.environ.get("GTA6_LAUNCHER_PLAIN") != "1"
    if art:
        extra = """
    window.art { background-color: #05070d;
        background-image: linear-gradient(to bottom, alpha(#05070d, 0.3), alpha(#05070d, 0) 140px, alpha(#05070d, 0) 440px,
                                          alpha(#05070d, 0.6) 620px, #05070d 790px), url("@BG@");
        background-repeat: no-repeat, no-repeat; background-size: 100% 100%, 700px auto; background-position: 0 0, right -250px; }
    window.art headerbar { background-image: linear-gradient(alpha(#05070d, 0.7), alpha(#05070d, 0.35)); box-shadow: none; }
    window.art toolbarview, window.art preferencespage, window.art scrolledwindow, window.art viewport,
    window.art clamp { background: none; }
    window.art list.boxed-list { background-color: transparent; background-image: url("@GRAIN@"); background-size: 320px 320px;
        background-repeat: repeat; border: 1px solid alpha(white, 0.07); box-shadow: 0 6px 22px alpha(black, 0.4); }
    window.art list.boxed-list > row { background-color: transparent; }
    window.art list.boxed-list > row:hover { background-color: alpha(white, 0.045); }
    window.art .glass { background-image: url("@GLASS@"); background-size: 420px 420px; border-radius: 16px;
        border: 1px solid alpha(#b4c0ff, 0.16); box-shadow: 0 8px 28px alpha(black, 0.5), inset 0 1px alpha(white, 0.06); }
    window.art .hero { padding-bottom: 170px; }
    window.art .hero-title { text-shadow: 0 2px 14px alpha(black, 0.75); }
    window.art .hero-sub { opacity: 0.85; text-shadow: 0 1px 8px alpha(black, 0.85); }
    window.art .heading, window.art .dim-label { text-shadow: 0 1px 6px alpha(black, 0.8); }
    window.art banner > revealer > widget { background-color: alpha(#ff7a3d, 0.22); }
    """
        for key, path in pics.items():
            extra = extra.replace(key, path.as_uri())
        css += extra.encode()

    class Launcher(Adw.Application):
        def __init__(self):
            super().__init__(application_id="local.gta6.launcher", flags=Gio.ApplicationFlags.NON_UNIQUE)
            self.cfg = load_config()
            self.cfg.setdefault("lang", default_lang())
            VARIANT["test"] = bool(self.cfg.get("variant", 0)) and has_test()

        @property
        def t(self) -> dict:
            return T[self.cfg["lang"]]

        def do_activate(self):
            provider = Gtk.CssProvider()
            provider.connect("parsing-error", lambda _p, _s, e: print(f"css: {e.message}", file=sys.stderr))
            provider.load_from_data(css)
            Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), provider,
                                                      Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
            Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
            self.win = Adw.ApplicationWindow(application=self, title="GTA VI", default_width=600, default_height=920)
            if art:
                self.win.add_css_class("art")
            self.build()
            GLib.timeout_add_seconds(3, self.refresh_running)
            if selftest:
                for lang in ("en", "ru"):
                    self.cfg["lang"] = lang
                    self.build()
                print("selftest: window built in ru and en", flush=True)
                self.quit()
                return
            self.win.present()
            # GTA6_LAUNCHER_SCROLL=end: scrolled to the bottom once shown (for screenshots of the advanced group).
            if os.environ.get("GTA6_LAUNCHER_SCROLL") == "end":
                GLib.timeout_add(600, self.scroll_end)

        def scroll_end(self):
            stack = [self.win.get_content()]
            while stack:
                w = stack.pop()
                if isinstance(w, Gtk.ScrolledWindow):
                    adj = w.get_vadjustment()
                    adj.set_value(adj.get_upper() - adj.get_page_size())
                    return False
                child = w.get_first_child()
                while child:
                    stack.append(child)
                    child = child.get_next_sibling()
            return False

        # -- the whole window, built again when the language changes
        def build(self):
            t = self.t
            toolbar = Adw.ToolbarView()
            header = Adw.HeaderBar()
            header.set_title_widget(Adw.WindowTitle(title="GTA VI", subtitle=t["subtitle"]))
            lang = Adw.ToggleGroup(css_classes=["round"])
            for code in ("ru", "en"):
                lang.add(Adw.Toggle(label=code.upper(), name=code))
            lang.set_active_name(self.cfg["lang"])
            lang.connect("notify::active-name", self.on_lang)
            header.pack_end(lang)
            toolbar.add_top_bar(header)
            self.banner = Adw.Banner(title=t["running"])
            toolbar.add_top_bar(self.banner)
            page = Adw.PreferencesPage()
            toolbar.set_content(page)
            self.win.set_content(toolbar)

            if KIND is None:
                page.add(Adw.PreferencesGroup(title=t["no_backend"]))
                return

            # Hero.
            hero = Gtk.Box(spacing=18, css_classes=["hero"])
            logo = (game_dir() or Path("/nonexistent")) / "xbs_logo_150.png"
            if logo.exists():
                pic = Gtk.Picture.new_for_filename(str(logo))
                pic.set_size_request(96, 96)
                hero.append(pic)
            else:
                hero.append(Gtk.Image(icon_name="applications-games-symbolic", pixel_size=72))
            titles = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER, spacing=4)
            titles.append(Gtk.Label(label="GTA VI", xalign=0, css_classes=["hero-title"]))
            sub = t["build"].format(b=build_id()) + (f"  ·  {t['test_badge']}" if VARIANT["test"] else "")
            titles.append(Gtk.Label(label=sub, xalign=0, css_classes=["hero-sub", "warning"] if VARIANT["test"] else ["hero-sub"]))
            hero.append(titles)
            g = Adw.PreferencesGroup()
            g.add(hero)
            page.add(g)

            # Last game.
            self.info = last_game()
            last = Adw.PreferencesGroup(title=t["last"])
            page.add(last)
            if self.info["kind"] == "none":
                last.add(Adw.ActionRow(title=t["none"]))
            else:
                last.add(self.last_card())

            # Play.
            g = Adw.PreferencesGroup()
            self.play = Gtk.Button(label=t["play"], halign=Gtk.Align.CENTER, css_classes=["pill", "play"])
            self.play.connect("clicked", self.on_play)
            g.add(self.play)
            page.add(g)

            # The rows always seen (CGBJ-115): graphics, night, frame generation, the trainer.
            g = Adw.PreferencesGroup(title=t["options"], description=t["options_desc"])
            if has_test():
                row = Adw.ComboRow(title=t["variant"], subtitle=t["variant_sub"],
                                   model=Gtk.StringList.new([t["variant_main"], t["variant_test"]]))
                row.set_selected(1 if VARIANT["test"] else 0)
                row.connect("notify::selected", self.on_variant)
                g.add(row)
            for key, title, sub, default, choices in MAIN:
                if key == "night" and KIND != "bench":
                    continue
                row = Adw.ComboRow(title=t[title], subtitle=t[sub],
                                   model=Gtk.StringList.new([t[c[0]] for c in choices]))
                row.set_selected(picked(self.cfg, key, default, choices))
                row.connect("notify::selected", self.on_combo, key)
                g.add(row)
            for key, default in MAIN_SWITCHES + ([(MEASURE, False)] if KIND == "bench" else []):
                row = Adw.SwitchRow(title=t[key], subtitle=t[f"{key}_sub"])
                row.set_active(bool(self.cfg.get(key, default)))
                row.connect("notify::active", self.on_switch, key)
                g.add(row)
            page.add(g)

            # Everything else, folded (GTA6_LAUNCHER_EXPAND=1 opens it: screenshots).
            g = Adw.PreferencesGroup()
            more = Adw.ExpanderRow(title=t["advanced"], subtitle=t["advanced_desc"])
            more.set_expanded(os.environ.get("GTA6_LAUNCHER_EXPAND") == "1")
            g.add(more)
            window = Adw.SwitchRow(title=t["window"], subtitle=t["window_sub"])
            window.set_active(bool(self.cfg.get("window", False)))
            window.connect("notify::active", self.on_switch, "window")
            more.add_row(window)
            for key, title, sub, choices in ADVANCED:
                if key == "console" and KIND == "bench":
                    continue
                if key in BENCH_ONLY and KIND != "bench":
                    continue
                labels = [t.get(c[0], c[0]) for c in choices]
                row = Adw.ComboRow(title=t[title], model=Gtk.StringList.new(labels))
                if sub:
                    row.set_subtitle(t[sub])
                row.set_selected(picked(self.cfg, key, 0, choices))
                row.connect("notify::selected", self.on_combo, key)
                more.add_row(row)
            guard = Adw.SwitchRow(title=t["guard_row"], subtitle=t["guard_row_sub"])
            guard.set_active(bool(self.cfg.get("guard", True)))
            guard.connect("notify::active", self.on_switch, "guard")
            more.add_row(guard)
            self.extra = Adw.EntryRow(title=t["extra"], show_apply_button=True)
            self.extra.set_text(str(self.cfg.get("extra", "")))
            self.extra.set_tooltip_text(t["extra_hint"])
            self.extra.connect("apply", self.on_extra)
            more.add_row(self.extra)
            if KIND == "runsh":
                gd = run_conf_game()
                row = Adw.ActionRow(title=t["game_dir"], subtitle=str(gd) if gd else t["game_dir_none"])
                btn = Gtk.Button(label=t["choose"], valign=Gtk.Align.CENTER)
                btn.connect("clicked", self.on_choose_game, row)
                row.add_suffix(btn)
                more.add_row(row)
            reset = Adw.ButtonRow(title=t["reset"])
            reset.connect("activated", self.on_reset)
            more.add_row(reset)
            page.add(g)

            # Logs.
            g = Adw.PreferencesGroup(title=t["logs"])
            for title, sub, handler in (("log_last", "log_last_sub", self.open_log),
                                        ("logs_dir", "logs_dir_sub", self.open_logs)):
                row = Adw.ActionRow(title=t[title], subtitle=t[sub], activatable=True)
                row.add_suffix(Gtk.Image.new_from_icon_name("go-next-symbolic"))
                row.connect("activated", handler)
                g.add(row)
            page.add(g)
            self.refresh_running()

        def last_card(self):
            t, info = self.t, self.info
            card = Gtk.Box(spacing=20, css_classes=["glass" if art else "card", "card-pad"])
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER)
            box.append(Gtk.Label(label=str(info["fps"]) if info.get("fps") else "—", css_classes=["fps-big"]))
            box.append(Gtk.Label(label=t["fps_world"], css_classes=["fps-unit"]))
            card.append(box)
            right = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, valign=Gtk.Align.CENTER, hexpand=True)
            kind = info["kind"]
            cls = {"ok": "status-ok", "running": "status-warn"}.get(kind, "status-bad")
            icon = {"ok": "emblem-ok-symbolic", "running": "media-playback-start-symbolic"}.get(kind, "dialog-warning-symbolic")
            status = Gtk.Box(spacing=8)
            status.append(Gtk.Image.new_from_icon_name(icon))
            status.append(Gtk.Label(label=ending(t, info), xalign=0, wrap=True, css_classes=[cls]))
            right.append(status)
            lines = [f"{info.get('started') or '?'} · {duration(t, info.get('seconds'))}"]
            if info.get("fps"):
                lines.append(t["range"].format(a=info["fps_min"], b=info["fps_max"])
                             + (t["shown"].format(n=info["fps_shown"]) if info.get("fps_shown") else ""))
            if info.get("guard"):
                lines.append(t["guard"].format(v=t["guard_ok"] if info["guard"] == "ok" else t["guard_bad"]))
            for line in lines:
                right.append(Gtk.Label(label=line, xalign=0, wrap=True, css_classes=["dim-label"]))
            card.append(right)
            return card

        # -- handlers
        def refresh_running(self):
            running = game_running()
            if hasattr(self, "banner"):
                self.banner.set_revealed(running)
            if hasattr(self, "play"):
                self.play.set_sensitive(not running)
            return True

        def on_lang(self, group, _param):
            name = group.get_active_name()
            if name and name != self.cfg["lang"]:
                self.cfg["lang"] = name
                save_config(self.cfg)
                GLib.idle_add(lambda: (self.build(), False)[1])

        def on_variant(self, row, _param):
            test = row.get_selected() == 1
            if test != VARIANT["test"]:
                VARIANT["test"] = test
                self.cfg["variant"] = int(test)
                save_config(self.cfg)
                GLib.idle_add(lambda: (self.build(), False)[1])

        def on_switch(self, row, _param, key):
            self.cfg[key] = row.get_active()
            save_config(self.cfg)

        def on_combo(self, row, _param, key):
            self.cfg[key] = int(row.get_selected())
            save_config(self.cfg)

        def on_extra(self, row):
            words = row.get_text().split()
            bad = [w for w in words if not SETTING.match(w)]
            if bad:
                row.add_css_class("error")
                row.set_tooltip_text(self.t["extra_bad"].format(s=" ".join(bad)))
                return
            row.remove_css_class("error")
            self.cfg["extra"] = " ".join(words)
            save_config(self.cfg)

        def on_choose_game(self, _btn, row):
            dialog = Gtk.FileDialog(title=self.t["game_dir"])

            def done(d, res):
                try:
                    folder = d.select_folder_finish(res)
                except GLib.Error:
                    return
                if folder and folder.get_path():
                    set_run_conf_game(folder.get_path())
                    row.set_subtitle(folder.get_path())

            dialog.select_folder(self.win, None, done)

        def on_reset(self, _row):
            self.cfg = {"lang": self.cfg["lang"]}
            save_config(self.cfg)
            self.build()

        def on_play(self, _btn):
            if game_running():
                self.refresh_running()
                return
            t = self.t
            play = " ".join(shlex.quote(a) for a in command(self.cfg))
            me = " ".join(shlex.quote(a) for a in [sys.executable, str(Path(__file__).resolve()),
                                                  "--summary", "--lang", self.cfg["lang"]])
            script = (f"cd {shlex.quote(str(ROOT))}; {play}; echo; echo '──────── {t['result']} ────────'; {me}; "
                      f"echo; read -r -p {shlex.quote(t['close'] + ' ')} _")
            subprocess.Popen(terminal(script), start_new_session=True)
            # (CGBJ-116) The measured run is one run: the next Play is an ordinary one.
            if self.cfg.pop(MEASURE, None):
                save_config(self.cfg)
            self.quit()

        def open_log(self, _row):
            log = self.info.get("log")
            if log and Path(log).exists():
                subprocess.Popen(["xdg-open", log], start_new_session=True)

        def open_logs(self, _row):
            logs = self.info.get("logs")
            if logs and Path(logs).exists():
                subprocess.Popen(["xdg-open", logs], start_new_session=True)

    return Launcher().run([sys.argv[0]])


if __name__ == "__main__":
    argv = sys.argv[1:]
    lang = argv[argv.index("--lang") + 1] if "--lang" in argv and argv.index("--lang") + 1 < len(argv) else None
    lang = lang if lang in T else load_config().get("lang", default_lang())
    VARIANT["test"] = bool(load_config().get("variant", 0)) and has_test()
    if "--summary" in argv:
        print(summary_text(lang))
        sys.exit(0)
    if "--json" in argv:
        print(json.dumps(last_game(), ensure_ascii=False))
        sys.exit(0)
    sys.exit(window_main("--selftest" in argv))
