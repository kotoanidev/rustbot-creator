# Performance

Measurements against the budgets of D-038, on the owner's laptop (i7-1355U, 16 GB RAM, Iris
Xe, Fedora 44 KDE on Wayland) unless noted.

| Date | Path | Budget | Measured | How |
|---|---|---|---|---|
| 2026-11-22 | Code generation, 501 nodes | ≤ 100 ms | 7.6 ms per run | `cargo test -p rustbot-codegen --release -- --ignored budget --nocapture` |
| 2026-11-23 | Code generation, 501 nodes, after branching codegen (C-017) | ≤ 100 ms | 62 ms, then 18.5 ms after the fix | same test |
| 2026-11-23 | Validation and warnings, 501 nodes (the editor runs them as it draws, D-090) | within a frame | 0.69 ms per run | same test |
| 2026-11-23 | Frame time, 500 nodes, with problem marks (D-090), 600 frames × 3 runs | ≤ 16.6 ms p99 | p50 5.7 ms, p99 8.7–9.7 ms, max 11.5–13.9 ms | `RUSTBOT_MEASURE=frames target/release/rustbot-creator <project>` |
| 2026-11-22 | Installing the private toolchain (rustup + Rust 1.100.0, minimal) | — | 29.2 s | `cargo test -p rustbot-toolchain -- --ignored install --nocapture` |
| 2026-11-22 | First build of `/ping` (djs-rs and all crates, debug) | — | 41.8 s | same test |
| 2026-11-22 | Rebuild after a small change | ≤ 10 s | 1.1 s | same test |
| 2026-11-23 | The same test again: install / first build / rebuild | ≤ 10 s rebuild | 72.7 s / 33.2 s / 0.94 s | same test (install time depends on the network) |
| 2026-11-23 | Startup to the first frame, release, warm (3 runs) | ≤ 500 ms | 192–218 ms | `RUSTBOT_MEASURE=1 target/release/rustbot-creator <project>` |
| 2026-11-23 | Startup to the first frame, release, first run after a build (cold caches) | ≤ 500 ms | 1.09 s ✗ | same |
| 2026-11-23 | Memory (RSS), one project: 2 nodes / 500 nodes | ≤ 200 MB | 108 MB / 130 MB | `VmRSS` in `/proc/<pid>/status` after 8 s |
| 2026-11-23 | Frame time, graph of 500 nodes (35 on screen), 600 frames × 3 runs | ≤ 16.6 ms p99 | p50 2.9–4.6 ms, p99 6.8–10.0 ms, max 10–17 ms | `RUSTBOT_MEASURE=frames target/release/rustbot-creator <project>` |
| 2026-11-23 | Frame time, graph of 2 nodes, as a baseline | — | p50 1.9 ms, p99 4.1 ms | same |
| 2026-11-30 | Frame time, `/ban` of the moderation sample (6 nodes, fitted to 57%), with the dot grid (D-220) / without, 600 frames × 2 runs each | ≤ 16.6 ms p99 | on CPU p50 5.2–5.7 / 3.0–5.2 ms, p99 9.3–9.5 / 7.5–8.7 ms (a noisy machine) | `RUSTBOT_MEASURE=frames`, the grid switched off by a temporary variable |
| 2026-11-30 | The dot grid's cost, forced to a 6 px step (about 13,000 dots) / none | — | on CPU p50 10.1–10.4 / 3.0–4.3 ms: about 0.5 µs a dot. Dots are kept 18 px apart, so a maximized window has about 4,000 (≈ 2 ms) | same |
| 2026-12-06 | Startup to the first frame, release, warm: the start page / a 2-node project / 501 nodes (3–4 runs) | ≤ 500 ms | 237–286 / 223–245 / 196–361 ms; the first run after a build 538 ms | `RUSTBOT_MEASURE=1 target/release/rustbot-creator [<project>]` |
| 2026-12-06 | Frame time, 501 nodes in one row (about 19 on screen), after the phase 18 redesign: before / after the fix below, 600 frames × 2 runs | ≤ 16.6 ms p99 | on CPU p50 12.9–14.5 / 7.6–7.8 ms, p99 20.7–22.2 ✗ / 10.3–12.5 ms | `RUSTBOT_MEASURE=frames target/release/rustbot-creator <project>` |
| 2026-12-06 | Frame time, 501 nodes all on screen (fitted at the lowest zoom, 0.3) | — | on CPU p50 21.7 ms, p99 37 ms (25 / 45 ms before the fix) | same |
| 2026-12-06 | Frame time, 501 nodes all on screen at zoom 0.3, after simpler nodes far out (D-227): lines as bars, then nodes painted by one canvas | ≤ 16.6 ms p99 | on CPU p50 15.4–15.6 ms, p99 24–28 ms; then p50 10.4–10.6 ms, p99 15.5–16.7 ms | same |
| 2026-12-06 | Frame time, graph of 2 nodes, with the dot grid | — | on CPU p50 4.9–5.5 ms, p99 7.2–10.6 ms | same |

On Windows 11 (i5-10400F, 16 GB RAM, GeForce GTX 1650), at 1.1.0 of gpui-kit:

| Date | Path | Budget | Measured | How |
|---|---|---|---|---|
| 2026-12-22 | Startup to the first frame, release: a 2-node project / 501 nodes (3 runs) | ≤ 500 ms | 292–432 / 345–366 ms | `RUSTBOT_MEASURE=1`, as above |
| 2026-12-22 | Frame time, graph of 2 nodes / 501 nodes, 600 frames | ≤ 16.6 ms p99 | p50 1.4 / 4.2 ms, p99 2.5 / 6.2–6.8 ms, max 10 / 12 ms | `RUSTBOT_MEASURE=frames`, as above |
| 2026-12-22 | Memory (working set), one project: 2 nodes / 501 nodes | ≤ 200 MB | 70 MB / 79 MB | `Get-Process` after 8 s |
| 2026-12-22 | Code generation, 501 nodes | ≤ 100 ms | 43 ms per run | the `budget` test, as above |
| 2026-12-22 | Validation and warnings, 501 nodes | within a frame | 3.0 ms per run, kept until the graph changes (2.7 ms before the warning of C-078) | same test |
| 2026-12-22 | Installing the private Rust / a first bot build / a rebuild after a small change | — | 31 s / 70 s / 6.4 s | `cargo test -p rustbot-toolchain -- --ignored install` |
| 2026-12-22 | A new line in Logs with 100 / 1000 / 5000 lines, debug build | — | 9 / 73 / 336 ms, so only the last 500 are drawn (C-079) | a temporary test |

## Notes

- **How frames are measured.** `RUSTBOT_MEASURE=frames` keeps the editor redrawing and
  times 600 frames from the start of the window's render to the end of its paint. It also
  reads how long the UI thread was on a CPU (`/proc/thread-self/schedstat`), and the two
  agree, so the numbers are the app's own work, not waiting for other programs. Timing
  the interval between frames was tried first and dropped. It depends on the display's
  refresh rate and on the compositor (KDE gave p50 8.4–16.7 ms for the same graph), and
  even a 2-node graph had a p99 up to 43 ms. The GPU's share is not in these numbers.
- **500-node graph (2026-11-23).** At first every frame drew all 500 nodes and 499 wires,
  each wire as its own GPU path, at ~50 ms between frames. These changes fixed it:
  - The editor draws only the nodes and wires that touch the screen.
  - Wires of one colour are one path. gpui rasterizes each path on its own, and ~35
    single-wire paths cost ~8 ms.
  - Nodes have no shadow.
  - The first frame draws nothing until the canvas knows its size. Before, that frame
    drew all 500 nodes and took 31–36 ms.
- **Cold start.** The first start after a build reads the binary and fonts from disk and
  prepares the GPU pipeline, so it is slower (1.09 s once). A normal start is 150–280 ms.
- **Branching codegen (2026-11-23):** after C-017, each node nested the rest of its chain
  inside its own tokens, so a chain of 500 copied its tail 500 times (62 ms). Nodes that
  follow one another are now appended to one stream. The remaining gap to 7.6 ms is the
  test graph itself: its 500 replies each carry a reply and a follow-up branch (C-020).
- **Checks on every frame (2026-12-06).** After phase 18, a 501-node graph in one row took
  p50 13–15 ms. Timing the editor's parts showed the problem marks (`validate` and
  `warnings`) took 4.6 ms a frame, the wires 2.2 ms and the visible nodes 0.9 ms. Two
  fixes:
  - The validation walks visited every edge at every node. They now look edges up by the
    node they leave.
  - The editor keeps the marks until the graph, the memory or the plugins change, as
    `AppState::generated` keeps the code (C-067).
  With every node on screen, drawing 500 nodes with their content still took about
  20 ms. Below 50% zoom, nodes are now painted without their text by one canvas, and only
  their titles stay elements (D-227).
