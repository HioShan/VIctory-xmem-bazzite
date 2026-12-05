# With and without frame generation (5 December 2026)

Two games of story mode one after the other on the same build (this branch at its 5 December state, upstream `main`
`b581f7e` merged in): eleven minutes with our frame generation, then twenty minutes without it. Driving around the
city both times, not the same route, so this is two games side by side and not a controlled comparison. No logs,
saves or screenshots here, only the figures.

PC: Ryzen 7 9700X, 32 GB, RX 9070 XT 16 GB (Resizable BAR), Bazzite, GE-Proton 11-16.

Settings: Series X, 1920x1080 output, PC FSR 4 at render scale 0.75, the Pretty preset (`VICTORY_LOD_SCALE=0.7`), ray
tracing off, the line of "Settings we play with" in [BAZZITE.md](../BAZZITE.md); the second game without the four
`VICTORY_FRAMEGEN…` settings.

What the player said: the game got noticeably better than the day before, there are still many micro-freezes, and
without frame generation there are far, far fewer.

## Frames

From the 5-second `stats: frame` lines with a real scene (draws over 2,000); "long" is a frame of 50 ms or more, from
the `long frame` lines, counted after the first minute in the world.

| | With frame generation | Without |
|---|---:|---:|
| Minutes counted (after the first one in the world) | 9.8 | 18.8 |
| Real frames a second, median | 36.9 | 43.9 |
| The slowest tenth of the windows | 26.8 | 34.3 |
| Frames shown a second, median | 80.4 | 43.9 |
| ms a frame, median | 27.1 | 22.8 |
| Preparing, ms a frame | 4.6 | 3.3 |
| Waiting for the card, ms a frame | 7.0 | 7.4 |
| Draws a frame, median | 6,714 | 6,442 |
| Texture megabytes a frame, median | 6.5 | 4.2 |
| Long frames a minute | 82 | 34 |
| of 60 ms or more, a minute | 48 | 18 |
| of 80 ms or more, a minute | 12.2 | 6.9 |
| of 100 ms or more, a minute | 2.6 | 2.0 |

With frame generation a real frame takes 4 ms longer (the card also makes the frames in between), so the same burst
of texture loading crosses 50 ms more often; the game with it also streamed more (6.5 MB a frame against 4.2). The
longest stops (100 ms or more) are about as many in both. Frame generation's presenting thread sends its work to the
same queue of vkd3d-proton that the title's page mappings wait for; whether that adds to the waits is not measured
yet.

## What the long frames carry

| | With frame generation | Without |
|---|---:|---:|
| Long frames in all | 883 | 715 |
| with 8 MB of textures or more | 703 (80 %) | 542 (76 %) |
| with a pipeline bound for the first time | 130 (15 %) | 103 (14 %) |
| with a shader translated | 8 | 7 |
| Mean wait for textures still on their way to the card, ms | 18.2 | 13.5 |
| Mean preparing, ms | 9.2 | 7.0 |
| Mean megabytes of textures | 22.8 | 24.9 |

## Minute by minute, without frame generation

Long frames follow the megabytes of textures a frame (the title streaming the world in as the player drives), not the
minute of the game. The card's memory, as the system counts it for the whole PC, is full from the fifth minute.

| Minute | Long frames | Frames / s | Texture MB a frame | Draws | Card memory in use, MB |
|---:|---:|---:|---:|---:|---:|
| 0 | 91 | 71.6 | 3.8 | 2,776 | 8,482 |
| 1 | 126 | 34.8 | 8.4 | 7,953 | 12,020 |
| 2 | 13 | 43.7 | 6.7 | 5,501 | 13,228 |
| 3 | 2 | 43.7 | 2.4 | 6,076 | 13,342 |
| 4 | 5 | 45.6 | 4.1 | 5,242 | 13,782 |
| 5 | 23 | 45.3 | 4.8 | 5,689 | 14,156 |
| 6 | 9 | 51.8 | 2.2 | 4,467 | 14,349 |
| 7 | 16 | 55.9 | 2.5 | 3,275 | 14,355 |
| 8 | 4 | 56.3 | 0.9 | 3,701 | 14,357 |
| 9 | 15 | 59.3 | 2.9 | 4,208 | 14,359 |
| 10 | 16 | 44.2 | 5.8 | 5,616 | 14,373 |
| 11 | 32 | 40.3 | 6.7 | 7,140 | 14,377 |
| 12 | 115 | 34.3 | 11.5 | 8,235 | 14,389 |
| 13 | 7 | 44.9 | 2.0 | 8,699 | 14,454 |
| 14 | 15 | 44.2 | 2.7 | 9,424 | 14,483 |
| 15 | 31 | 44.5 | 5.6 | 6,347 | 14,606 |
| 16 | 41 | 39.6 | 7.0 | 9,273 | 14,671 |
| 17 | 89 | 37.0 | 7.7 | 8,697 | 14,623 |
| 18 | 41 | 40.4 | 3.9 | 6,950 | 14,690 |
| 19 | 19 | 47.9 | 2.0 | 4,440 | 14,678 |

The first two minutes are the load into the world (3,300 pipelines bound for the first time in minute 0).

## Minute by minute, with frame generation

| Minute | Long frames | Real frames / s | Texture MB a frame | Draws | Card memory in use, MB |
|---:|---:|---:|---:|---:|---:|
| 0 | 102 | 63.8 | 3.0 | 3,865 | 8,396 |
| 1 | 104 | 50.7 | 6.9 | 6,707 | 11,459 |
| 2 | 102 | 34.9 | 9.8 | 7,004 | 13,195 |
| 3 | 58 | 44.6 | 5.2 | 5,917 | 13,949 |
| 4 | 20 | 60.4 | 3.7 | 1,799 | 14,147 |
| 5 | 12 | 59.8 | 3.4 | 2,322 | 14,271 |
| 6 | 13 | 48.3 | 4.9 | 4,448 | 14,357 |
| 7 | 138 | 37.1 | 10.2 | 6,405 | 14,398 |
| 8 | 147 | 31.3 | 11.9 | 8,111 | 14,429 |
| 9 | 178 | 41.7 | 9.7 | 5,789 | 14,443 |
| 10 | 4 | 63.6 | 0.8 | 3,505 | 14,428 |

## The card's memory

The host's own share of the card settled at 12.6-13.0 GB of a 14.6 GB budget (87-89 %) from the fifth minute, with
6.3 GB of it in texture blocks. Under that pressure the host let go 27.7 GB of texture copies in the twenty minutes
without frame generation (1.4 GB a minute), about a tenth of what was uploaded in that time. Most of the load is new
textures as the player moves, not copies let go and made again.

Both games ended with a normal exit.
