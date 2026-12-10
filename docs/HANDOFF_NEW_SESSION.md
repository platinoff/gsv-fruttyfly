# gsv-fruttyfly - HANDOFF_NEW_SESSION

## Сталий стан

| Що | Значення |
|---|---|
| Репо | `S:/rust/gsv-fruttyfly` (portable plugin, MIT, локальний git; remote - FF-10, owner-gated) |
| Версія | `0.1.0` (FF-3 foraging benchmark, 2026-12-09) |
| HEAD | серія FF на main: `d0983c3` scaffold · `139a606` kit wiring · FF-1/FF-2/FF-3-коміти поверх (clean, без remote) |
| Тікети | FF-0 · FF-1 · FF-2 · FF-3 **done** · FF-4…FF-8 open · FF-9/FF-10 owner-gated |
| GSV-реєстрація | `S:/rust/GSV` commit `7f5f89c` (PRODUCTS.md + gsv.code-workspace; ahead 1, не запушено) |
| Rust | `stable-x86_64-pc-windows-gnu` (пін у `rust-toolchain.toml`); wasm32-unknown-unknown |
| Гейти | fmt ✓ · clippy `-D warnings` ✓ · **140 тестів** ✓ · `cargo xtask wasm` ✓ · bench 55.4 µs/тік (debug) · learn-bench «no clear effect» · foraging-bench «baseline ahead / no clear effect» |
| Ratio | Rust 95.0% коду (`.rs` / `.rs+.js+.json`) |
| Хаб | `http://127.0.0.1:9999`; лаб `:9781` (loopback) |
| Стан | FF-0…FF-3 закрито; наступний бенд - FF-4 (живі дроти до хабa) |

## Що вже є

- **core**: LIF-нейрони, розріджений коннектом (adjacency list), 105-нейронна
  схема мухи (16 sensory · 64 KC · 8 MBON · 4 DAN · 1 APL · 8 compass · 4 motor),
  k-WTA 8/64, трифакторне навчання KC→MBON, affordance-бандит, тіло/світ,
  організм із детермінованим тіком, JSON-чекпойнти.
- **hub**: `HubTransport`-шов + ureq-реалізація, чисті wire-хелпери (join,
  weights_matvec, register_tensor, chunk, f32↔LE, sha256), типізований
  `HubClient` із mesh-парсингом реального `GET /api/wgpu/mesh`.
- **lab**: axum `:9781`, стан-знімок, консоль-ring 400, tick/train/stimulus/reset,
  mesh-проксі з fail-open, тонка HTML/JS-сторінка.
- **cli**: `fruttyfly run | train | mesh | lab | connectome | fly`.
- **wasm**: raw ABI `ff_init/ff_step/ff_state_json/ff_state_len`, збірка
  `cargo xtask wasm`.
- **xtask**: `verify`, `wasm`, `loc`.
- **FF-1 hardening**: JSON import/export коннектому, per-population LIF-параметри,
  spike-raster ring у ядрі, `fruttyfly bench` (55.4 µs/тік debug), тести на
  розділення запахів, APL-гальмування і DAN-драйв.
- **FF-2 learning quality**: варіанти eligibility (Hebbian/STDP), дофамінові
  компартменти MBON, контрольований `learn-bench` (чесний вердикт «no clear
  effect» на 5×3000), повний чекпойнт v2, що відтворює наступний тік точно;
  виправлено реальний баг довжини матриці правила.
- **FF-3 foraging benchmark**: триармний `foraging-bench` (learning / frozen /
  random walk) на 1/3/6 food, 10 епізодів × фіксовані сіди, крива нагород по
  епізодах; чесний вердикт - навчання не випереджає random walk, а learning і
  frozen ідентичні (пластичність рухає ваги, але не поведінку) - деталі й числа
  в `docs/RESEARCH.md` §7.

## Наступні кроки (у порядку)

1. **FF-4** живі дроти до хабa (join/mesh/poll), fail-open доказ.
2. **FF-5** mesh compute: KC→MBON через `weights_matvec`.
3. **FF-6/7** лаб v2 + wasm у сторінці.
4. **FF-8** (наступний вільний бенд) + FF-11 (homeostatic excitability).
5. **FF-9/10** - лише за owner-рішенням (ліцензія конектому, remote/CI).

## Важливо

- MSYS2 bash, ніколи PowerShell; `unset RUSTUP_TOOLCHAIN` перед cargo.
- Не чіпати `S:/rust/GSV/target/live/`, `:8091`, токени, чужі репо.
- Хаб - fail-open: муха живе без нього.
- Детермінізм - контракт: жодного часу/OS-ентропії в `fruttyfly-core`.
- Біологічна чесність: спрощення документуються в `docs/RESEARCH.md`.
