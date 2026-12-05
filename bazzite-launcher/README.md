# GTA VI launcher (GTK 4 / libadwaita)

A small window for `./run.sh play`. **English** below, **по-русски** ниже.

## English

`gta6-launcher.py` is one Python file and needs nothing to build. It needs `python3` with PyGObject, GTK 4 and
libadwaita 1.7 or newer. Bazzite and Fedora KDE/GNOME have them. On Arch: `python-gobject gtk4 libadwaita`.

What the window has:

- **Last game.** The median FPS in the world, read from the log's `stats: frame` lines that have a real scene. How the
  game ended: a normal exit, a crash with its address, a hang (the chase-mission hang, upstream #57) or a GPU failure.
  The frame rate shown with frame generation, and the range guard's verdict.
- **Play.** Starts `./run.sh play` with the settings below on the command line, so they win over `run.conf`. It runs
  in a terminal: Konsole, GNOME Console, GNOME Terminal or xterm. The terminal prints the same summary when the game ends.
- **Rows always in sight** (since 4 December the window is plain). Graphics: Smooth, Balanced or Pretty. Pretty is
  `VICTORY_LOD_SCALE=0.7`; the other two add the shadow, foliage and distance settings of upstream's low and medium
  presets, without their FSR and ray-tracing lines. Frame generation (`VICTORY_FRAMEGEN=1`,
  `VICTORY_FRAMEGEN_DIRECT=1`, `VICTORY_FSR_HOST=1`). Mods and trainer (`VICTORY_MODS`).
- **Advanced**, one folded row. “Default” passes nothing. Inside: the console (`CONSOLE`), FSR 4 render scale
  (`VICTORY_FSR_HOST` + `VICTORY_FFX_SCALE`), FSR sharpening (`VICTORY_FSR_SHARPNESS`, which the game leaves off),
  output size (`VICTORY_OUTPUT`), ray tracing (`VICTORY_BVH_BUILDER`), page moving (`VICTORY_PAGES`), the performance
  panel (`VICTORY_PANEL`), windowed (`VICTORY_FULLSCREEN`) and the range guard (`VICTORY_RANGE_GUARD`). There is also
  a field for your own `VICTORY_X=value` settings and a folder picker for `GAME` in `run.conf`.
- **Logs.** Opens the last game's log or the `local/run/` folder.
- **Language.** RU and EN in the header bar. The first start follows `LANG`.
- **Look.** A coast at dusk behind the window, graphite under the lists, smoked glass under the last game: the three
  pictures in `launcher-assets/` (about 320 KB, made for this launcher, nothing from the game). Without that folder, or
  with `GTA6_LAUNCHER_PLAIN=1`, the window is plain libadwaita.

Settings are kept in `~/.config/gta6-launcher.json`.

Run it:

```sh
python3 bazzite-launcher/gta6-launcher.py
```

For a menu entry, copy `gta6-launcher.desktop` to `~/.local/share/applications/` and put your clone's path in its
`Exec=` line.

Other modes: `--summary [--lang ru|en]` prints the last game as text, `--json` prints it as JSON, and `--selftest`
builds the window without showing it.

## По-русски

`gta6-launcher.py` — один файл на Python, собирать ничего не нужно. Нужен `python3` с PyGObject, GTK 4 и
libadwaita не старше 1.7. В Bazzite и Fedora KDE/GNOME всё это уже есть. В Arch: `python-gobject gtk4 libadwaita`.

Что есть в окне:

- **Последняя игра.** Средний FPS в мире (по строкам `stats: frame` лога со сценой). Чем закончилась: обычный выход,
  вылет с адресом, зависание (как в погоне, upstream #57) или сбой видеокарты. FPS с генерацией кадров на экране и
  вердикт сторожа списков.
- **Играть.** Запускает `./run.sh play` с выбранными настройками в командной строке, так что они важнее `run.conf`.
  Игра идёт в терминале: Konsole, GNOME Console, GNOME Terminal или xterm. После выхода там же печатается итог.
- **Строки на виду** (с 4 декабря окно простое). Графика: «Плавно», «Баланс» или «Красиво». «Красиво» — это
  `VICTORY_LOD_SCALE=0.7`; два других добавляют настройки теней, растительности и дальности из пресетов low и medium
  основного xmem, без их строк про FSR и трассировку лучей. Генерация кадров. Моды и трейнер.
- **Для опытных**, одна сворачиваемая строка. «По умолчанию» ничего не передаёт. Внутри: консоль, масштаб рендера
  FSR 4, резкость FSR (`VICTORY_FSR_SHARPNESS`, в игре она выключена), разрешение вывода, трассировка лучей, перенос
  страниц на видеокарту, панель производительности, запуск в окне и сторож списков. Есть поле для своих настроек
  `VICTORY_X=значение` и выбор папки с игрой (`GAME` в `run.conf`).
- **Логи.** Открывает лог последней игры или папку `local/run/`.
- **Язык.** RU и EN в шапке. При первом запуске выбирается по `LANG`.
- **Оформление.** Побережье в сумерках за окном, графит под списками, дымчатое стекло под последней игрой: три
  картинки в `launcher-assets/` (около 320 КБ, сделаны для лаунчера, из игры ничего нет). Без этой папки или с
  `GTA6_LAUNCHER_PLAIN=1` окно выглядит как обычное libadwaita.

Настройки хранятся в `~/.config/gta6-launcher.json`.

Запуск:

```sh
python3 bazzite-launcher/gta6-launcher.py
```

Чтобы лаунчер был в меню приложений, скопируйте `gta6-launcher.desktop` в `~/.local/share/applications/` и
впишите в его строку `Exec=` путь к своей копии репозитория.
