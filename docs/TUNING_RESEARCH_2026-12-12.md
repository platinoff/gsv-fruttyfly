# Fly + lab tuning research (2026-12-12)

**Scope:** every tunable knob of `gsv-fruttyfly`, what is measured live today, ranked
recommendations, and what to leave alone. Numerics/mechanics only - no quality claims.
Per GSV canon: Rust-first, hub fail-open, determinism in `fruttyfly-core`, MSYS2 bash.

## 1. Live state (measured today on this box)

| What | Value |
|---|---|
| Lab / hub | `:9781` loopback · hub `:9999` alive v0.249.0 · mesh 2/2 ready `[39, 45]` |
| Auto life | 20 ticks/s default (slider 0..200), page fps ~9 |
| Page polling | state 50 ms at ≥50 ticks/s, 100 ms below, 1000 ms off; console 1 s; raster 1 s; mesh 5 s |
| Coding episode | 4 bugs / 5 arms (4 fixes + 1 decoy); solves in ~4 rounds |
| 5 episodes via UI | ~90 s blocking request |
| Episode curve (5×10 rounds) | rounds `[4,5,4,4,4]`, reward sums `[3.9,3.8,3.8,3.9,3.9]` - flat |

## 2. Knob inventory

### Brain (`fruttyfly-core`)
- Size: 105 neurons (16 sensory, 64 KC, 8 MBON, 4 DAN, 1 APL, 8 compass, 4 motor), 269 edges, 85 plastic; KC sparse code **8/64**.
- LIF per population (`circuits::population_params`): MBON threshold 0.3 / tau 30 ms / adaptation 0.05→0.4; motor tau 10 / threshold 0.9; inhibitory giant tau 10 / threshold 0.8; compass + sensory 15; dopaminergic 25.
- Three-factor rule: `eta 0.2`, `decay 0.95`, `w ∈ [0, 4]`, `ltd_ratio 0.5`.
- Reward baseline: `alpha 0.05`. Policy: `epsilon 0.15`, decay `×0.995` → floor 0.02 (only in `train_episode`).

### Body / world
- `dt 0.01 s`, max speed 0.6, turn rate 3.0, arena ±1.0.
- Chemotaxis reflex: probe 0.15, angle 0.6 rad, gain `3.0 × 0.6`.
- World: seeded food (`World::seeded(1.0, 2, 3, seed)`).

### Lab (`fruttyfly-lab`)
- Console ring 400 lines, event ring 256, raster default 120 steps, `MAX_TICKS_PER_CALL 1000`, auto cap 200/s.
- Coding: `rounds 1..20`, `episodes 1..20`; reward `+Δ tests` or `-0.1`; candidate pruning from failing tests; blind-phase fallback = unapplied arms.
- Hub: heartbeat 15 s, fresh window 60 s (fail-open when down).

## 3. Findings and ranked recommendations

**R1 (UX, do first): the page asks for 5 coding episodes (~90 s blocking).**
The endpoint is synchronous and the button gives no in-flight feedback.
Recommendation: 3 episodes (~50 s) and a disabled/“running” state on the button.
No correctness change.

**R2 (policy, real bug): the blind-phase fallback is index-ordered.**
When a compile error hides the failing tests, `fallback_arms` returns arms in index
order and `choose_from` surveys untried arms in that order - so the learned-bad decoy
can still be tried first (exactly the wasted round in episode 2 of the measured curve).
Recommendation: order the candidates by descending learned policy value before the
pick (the untried survey then hits the promising arms first). Needs a unit test.

**R3 (reward shape, real bug): a correct patch applied during a compile error is punished.**
With no failing test names the reward is `-0.1`, but the patch is not wasted - it pays
once compilation is fixed. The policy cannot tell “compile still broken” from “decoy”.
Recommendation: reward `0` for the unknown (compile-error) round, `-0.1` only for a
repeat of an applied arm or a decoy that was actually tested and failed.

**R4 (epsilon, low urgency): epsilon does not decay in coding episodes.**
`decay_epsilon` runs only in `train_episode`, so coding keeps 0.15 exploration forever
and decoys stay reachable. The measured curve is flat, so there is no evidence this is
the bottleneck - change only together with a measurement.

**R5 (auto life): keep 20/s default.**
fps ~9 is DOM/poll bound, not tick bound; the 200/s cap is a CPU guard. No change.

**R6 (hub rhythms): keep.**
1 s console / 1 s raster / 5 s mesh / 5 s heartbeat reads are cheap against the
loopback hub; the mesh panel does not need faster than the 5 s push cadence.

## 4. Leave alone (no evidence, high cost)

- Brain size, KC sparse `k=8/64`, LIF parameters: any change invalidates the documented
  circuit and needs a new evidence pass. There is no measurement showing they are wrong.
- Candidate pruning from the real test output: it is what makes episodes converge;
  do not stack more bandit heuristics on top.
- No speculative/MTP path: the fly has none, and none should be added.

## 5. Proposed next-session queue

| Ticket | What |
|---|---|
| FF-34 | R2: value-ordered blind-phase candidates + test |
| FF-35 | R3: reward 0 on the unknown compile-error round; -0.1 only for repeats/tested decoys |
| FF-36 | R1: page 3 episodes + in-flight button state |
| FF-37 | Measure again after FF-34/35: 5-episode curve, keep or revert with numbers |

### Re-measurement after FF-34/FF-35 (FF-37, 2026-12-12)

Same probe (fresh lab, `POST /api/lab/coding {rounds:10, episodes:5}`):

| Run | Rounds per episode | Reward sums |
|---|---|---|
| Before (FF-34/35) | `[4,5,4,4,4]` | `[3.9,3.8,3.8,3.9,3.9]` |
| After (FF-34/35) | `[4,5,4,4,4]` | `[4.0,4.0,4.0,3.9,4.0]` |

Verdict: **keep** FF-34/FF-35 - the round count is unchanged (no measurable
learning claim), the reward sums rose only because the blind compile-error
rounds now pay `0` instead of `-0.1` (the honest shape: those patches were not
wasted). The flat round curve is still explained by candidate pruning doing the
work, not by the policy.

Re-check the live numbers in §1 before claiming any improvement.
