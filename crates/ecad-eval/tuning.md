# Looks at held-out

Every run on E3b's held-out split, in order (`docs/evals.md`, E3c). After ten, ask whether to draw a fresh held-out.

## 1. `topo.via_cost=2.0` for `suggest-topo`, 2026-12-20T10:08:56Z

- At `5aea9ca`, on held-out's 59 boards. Default → this value: clean 9 → 8, breaking rules 10 → 12, open 40 → 38, failed 0 → 1; ratios open 0.962, quality 1.006, time 1.034.
- Held-out test: **fails (failed 0 → 1, breaking rules 10 → 12, clean 9 → 8, quality ratio 1.006)**.
- Train (`via-train`, 176 boards): clean 20 → 23, breaking rules 26 → 24, open 129 → 128; better: 2 fewer breaking rules, 3 more clean, open ratio 0.946, quality ratio 1.007.
- Kept: no. The held-out test failed (one board failed, two more breaking rules, one fewer clean), though train was better; `topo.via_cost` stays 3.0. The failed board is a panic in spade, the triangulation (`transistorfet__computie__k30-SBC`: "Failed to locate position"); without it the test still fails on breaking rules and clean. Route on train (`via-train-route`) had 4 more clean but 6 more breaking rules, and the same panic on `flypie__Ace-2019__acez180`. Runs: `via-quick`, `via-train`, `via-held-out`, `via-train-route`.

## 2. `negotiate.present_first=0.25` for `pathfinder`, 2026-12-20T12:13:17Z

- At `5aea9ca`, on held-out's 59 boards. Default → this value: clean 12 → 10, breaking rules 28 → 29, open 19 → 20, failed 0 → 0; ratios open 1.060, quality 0.999, time 1.043.
- Held-out test: **fails (breaking rules 28 → 29, clean 12 → 10, open ratio 1.060)**.
- Train (`e3c-negotiate-train`, 176 boards): clean 21 → 20, breaking rules 73 → 68, open 81 → 87; better: 5 fewer breaking rules, 1 fewer clean, open ratio 0.975, quality ratio 1.001.
- Kept: no. The held-out test failed: two fewer clean, one more breaking rules, open ratio 1.060. On train it was better only by trading boards breaking rules for boards left open (5 fewer breaking, 6 more open, one fewer clean); on quick every value of `present_first` and `present_growth` moved a board or two either way. `negotiate.present_first` stays 0.5. Runs: `e3c-negotiate-quick`, `e3c-negotiate-train`, `e3c-negotiate-heldout`.

## 3. `narrow.reach=0.0` for `route`, 2026-12-23T03:02:05Z

- At `8c1ca01`, on held-out's 59 boards. Default → this value: clean 22 → 23, breaking rules 0 → 0, open 36 → 35, failed 1 → 1; ratios open 1.041, quality 1.000, time 0.847.
- Held-out test: **fails (open ratio 1.041)**.
- Run backwards: narrow ends (`engine/neck.rs`) are the default here, and the value turns them off. So, off → on: clean 23 → 22, open ratio 0.961, time 1.18.
- Train (`train-off` → `train-on`, 176 boards, on the laptop, 600 s a board at most; 168 finished both times): clean 51 → 53, breaking rules 0 → 0, connections open 2808 → 2452, open ratio 0.887, CPU 1.18.
- Kept: not as they were. By the rule narrow ends fail for Route: one fewer clean. That's `expansion`, 27 connections, 0 → 2 open. Of the 58 boards that finished, 10 have fewer connections open and 2 more (1524 → 1442 in all). They're now tried only after rip-up, judged on core and train (progress log, "Narrow ends only after rip-up"). That wasn't run on held-out: this look led to it.

## 4. `narrow.reach=0.0` for `pathfinder`, 2026-12-23T04:01:57Z

- At `8c1ca01`, on held-out's 59 boards. Default → this value: clean 14 → 14, breaking rules 0 → 0, open 45 → 45, failed 0 → 0; ratios open 1.085, quality 1.000, time 0.981.
- Held-out test: **fails (open ratio 1.085)**.
- Run backwards, as look 3. Off → on: clean 14 → 14, open ratio 0.922, time 1.02.
- Train (as look 3; 170 finished both times): clean 25 → 28, breaking rules 3 → 3, connections open 6650 → 5928, open ratio 0.815, CPU 1.02.
- Kept: narrow ends pass for PathFinder: 15 boards have fewer connections open and none more (2912 → 2782 in all). PathFinder already tried them last.

## 5. `breed` against `improve-more`, 2026-12-24T06:22:46Z

- At `a26527e`, on held-out's 59 boards; the breeding plan's G4, not a knob. Both read at 3 × the CPU `improve` takes, on the 50 boards it finished in 25 minutes. `improve-more` → `breed`, seeds 1, 2, 3: clean 28 → 33, 34, 34; breaking rules 0 → 0; open 22 → 17, 16, 16; failed 0 → 0; ratios open 0.839, 0.828, 0.831, quality 0.991, 0.995, 0.996.
- Held-out test: **passes with every seed** (G4's limits: open ratio at most 0.95, quality ratio at most 1, no more failed or breaking rules, no fewer clean).
- Train (`g4-sample`, 30 boards drawn at random, seed 1, 27 finished): clean 13 → 15, open ratio 0.891, quality ratio 0.988. Core, three seeds: open ratio 0.892, 0.867, 0.882.
- Kept: yes, on to G5. The nine boards left out are ones Improve takes over 25 minutes on, so it isn't shown for those. Runs: `g4-held`, `g4-held-more`, `g4-held-s1` to `-s3`.

## 6. Routes laid again in bundles (N5) against `improve`, 2026-12-29

- At `a5e17db` with `evals/bundle-pairs/frozen.patch`, on held-out's 59 boards; the neat plan's N5, not a knob. Improve at 1,000 steps finished all 59; `KiCad__kicad-source-mirror__video` had no tracks laid, which leaves 58. Improve → the same boards laid again: neatness ratio 0.837, 56 neater and none less neat; open, breaking rules, vias, sharp bends and pads sharing a way up on none; 1.00% longer at most; 17% more bends; CPU 21.0% on top of Improve's, 99% on the worst board.
- Held-out test: **passes** (set beforehand: ratio under 1, nothing else worse on any board, at most 1% longer, no track tighter).
- Core (52 boards), where the settings were chosen: ratio 0.848, none less neat or worse otherwise, CPU 14.0%, 93% on the worst board. Train wasn't run.
- Kept: yes, to be brought to `main` as a choice. Runs: `n5-core`, `n5-held`, `n5-bundled`.
