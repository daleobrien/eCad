# Looks at held-out

Every run on E3b's held-out split, in order (`docs/routing_evals_plan.md`, E3c). After ten, ask whether to draw a fresh held-out.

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

