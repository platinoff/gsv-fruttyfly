# gsv-fruttyfly - HANDOFF_NEW_SESSION

## Сталий стан

| Що | Значення |
|---|---|
| Репо | `S:/rust/gsv-fruttyfly` (portable plugin, MIT; remote `origin` = `github.com/platinoff/gsv-fruttyfly`, public, 2026-12-11) |
| Версія | `0.1.0` (WASM-PERF band, 2026-12-10) |
| HEAD | FF-33 `7b1a5cf` + docs-коміт поверх (tuning research); `main` = `origin/main` після пушу |
| Тікети | FF-0…FF-20 · FF-21…FF-33 (multi-step coding episodes) · FE-1…FE-3 · WASM-PERF-0…4 · MESH-BRAIN MB-0…MB-4 **усі done** (FF-10 remote + CI закрито 2026-12-11) |
| Тюнінг | [`TUNING_RESEARCH_2026-12-12.md`](TUNING_RESEARCH_2026-12-12.md): інвентар усіх ручок, live-числа, R1-R6; FF-34…FF-37 закрито (re-measurement - round curve без змін, reward shape чесніший) |
| GSV-реєстрація | `S:/rust/GSV` (PRODUCTS.md + gsv.code-workspace), запушено на origin/main |
| Rust | `stable-x86_64-pc-windows-gnu` (пін у `rust-toolchain.toml`); wasm32-unknown-unknown |
| Гейти | fmt ✓ · clippy `-D warnings` ✓ · **246 тестів** ✓ · `cargo xtask wasm` ✓ (188 719 B; wasm-opt -O3: -23.4% розміру, +25% часу → не прийнято) · bench ~71 µs/тік (debug, load-dependent) · learn-bench «no clear effect» (reward 2.8) · foraging-bench «learning leads» на 6 food/1000 · mesh-compute max_err 0.0 · **mesh-forward 6/6 груп, max_err 0.0** · **mesh tick 34.6–43.3 s = 0.023–0.029 ticks/s, stop-rule за бюджетом живцем** · **mesh UI у браузері: 0 console errors, UI-тік 59.7 s** · lab live |
| CI | GitHub Actions run `48737098438` **success**: ubuntu-latest 1m9s · windows-latest 2m53s (`RUSTUP_TOOLCHAIN: stable` лише в CI; локальний GNU-пін не змінено) |
| Ratio | Rust 95.76% коду (`.rs` / `.rs+.js+.json`) |
| Хаб | `http://127.0.0.1:9999`; лаб `:9781` (loopback) |
| Стан | усі тікети закрито; FF-34…FF-37 (тюнінг) і FF-38…FF-42 (completeness band) закрито 2026-12-12; наступний бенд - за owner-піком |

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
- **FF-4 live hub wires**: `mesh --join --polls N` - join як `fruttyfly-sim`
  (peer #46 на живому хабі), mesh-знімок, poll-цикл із поновленням 60-секундної
  peer-lease; `PollStats`/`poll_round` ковтають транспортні помилки (fail-open),
  хаб-down не вбиває локальну муху.
- **FF-5 mesh compute**: `mesh-compute` - навчені `8x64` KC→MBON ваги у хаб
  (`fruttyfly.kc_mbon`), шардований `weights_matvec` з реальним KC-кодом,
  читання перевірених шард-результатів і порівняння з локальним `W*x`; на
  живому хабі hub `max_err_model` 0.0 і локальна різниця 0.0. Чесний ліміт:
  mesh round-trip у секундах проти ~8 µs локально - на цьому розмірі mesh не
  швидший.
- **FF-6 web lab v2**: SSE-консоль (`/api/lab/console/stream`, fallback на
  polling), spike-raster canvas (`/api/lab/raster`), клікабельні affordance-
  контролі (`/api/lab/affordance`), опційний LAN-токен на `/api/*` (авто при
  `--allow-lan`, `--token` вручну).
- **FF-7 wasm brain у сторінці**: лаб віддає `fruttyfly_wasm.wasm`
  (`application/wasm`, 404 → fail-open на серверний мозок), сторінка
  інстанціює його через raw ABI, крокує локально і читає стан через
  `ff_state_json`; «Sync to server» швидко доганяє серверний тік (детермінізм
  seed+ticks), «Verify +50» порівнює wasm і сервер після 50 тіків.
- **FF-8 CLI polish**: `train --json`, `fly --watch [--interval-secs]
  [--count]`, `checkpoint save|load` на повному v2-чекпойнті; exit 0 на
  успіх, 1 на помилку команди (clap usage - 2).
- **FF-11 homeostatic excitability**: SFA у LIF (`adapt_inc/decay/max`,
  serde-дефолти) на MBON і APL; `apply_compartments` тепер `Result` -
  невідповідність форм це помилка, а не тихий нуль; property-тести на всі
  розміри популяцій.
- **FF-12 MBON→motor influence**: readout перебудовано (approach MBON → forward,
  avoid MBON → brake, вага 6.0; brake-pacemaker 3.0→0.4; eta 0.01→0.2);
  два тести доводять, що навчені ваги змінюють моторну команду, і foraging на
  6 food/300 тіків більше не однаковий (learn 2.0 vs frozen 1.8; random 3.95
  досі попереду).
- **FF-13 lab UX**: серверний auto-life тікер (`POST /api/lab/auto`,
  0..200 тіків/с) - муха живе без кліків; більша муха з крилами й напрямком;
  тултіпи + рядок зворотного звʼязку на кожну кнопку; wasm-verify паузить auto
  і не порівнює неузгоджені мозки (sync точний: delta tick 0, pos 0.00e+0).
- **FF-14 wall reflex**: крок у стіну дзеркалить heading від неї (кут - обидві
  компоненти), тож муха відскакує всередину арени замість того, щоб тертись
  уздовж стіни. Random walk виграв найбільше (1000-тік 6 food: 4.0 → 9.2),
  мозковий політ лишився 4.6 - рефлекс виправив буксування, не слабку політику.
- **FF-15 speed slider + cluster load**: повзунок 0..200 тіків/с до
  `POST /api/lab/auto`; панель навантаження - CPU/RAM/disk хаба і per-peer mesh
  load (MFLOPS, claimed/limit, quota) через нові парсери `SysLoad` і
  `CapabilityRow` (fail-open, коли хаб недоступний).
- **FF-16 fps + adaptive poll**: лічильник реальних перемальовок; полінг стану
  50 мс на швидкості ≥50 тіків/с, 100 мс коли auto, 1 с коли вимкнено.
- **FF-17 fast/slow render split**: арена/крива - на кожен полінг, панель
  політики й важкий текст - не частіше 1 раза на секунду (прибирання DOM-шуму).
- **FE-2 terminal brick**: `POST /api/lab/terminal` виконує лише фіксований
  allowlist (`cargo check -p fruttyfly-core`, `cargo --version`,
  `rustc --version`) у дереві продукту, логує хвіст у консоль і підкріплює
  `console-log` affordance результатом; у лабі - кнопка Sandbox check.
- **FE-1 worker loop**: `mesh --join --work N` - муха-пір полить хаб, виконує
  отриманий probe-таск локально (`matmul64` з f32/f64 звіркою) і постить
  результат через `/api/wgpu/task/result`; невідомі/важкі op - відмова, а не
  фальшивий `ok`. Живцем: peer #46, 2 раунди idle (хаб маршрутизує до вже
  доведених пірів - задокументована реальність routing-у).
- **FE-3 coding loop**: `POST /api/lab/coding` - 5-армова політика обирає
  символічний патч для крихітного Rust-крейта в `target/fly-sandbox`, реальний
  `cargo test` платить арму (+1/-0.5); живцем за 6 раундів бандіт зійшовся на
  mesh-compute v 1.00 (вивчення арму, не генерація коду).
- **FF-18 chemotaxis reflex**: порівняння запаху попереду/ліворуч/праворуч і
  обмежений turn-bias - муха тепер справді йде на їжу (learn-bench reward
  0.2 → 2.8, meals 4 → 56; на 1000 тіках вона виграє у random walk за всіх
  щільностей, одна строка - «learning leads»). Це сенсорний рефлекс, не
  навчання MB - чесно зафіксовано в RESEARCH §7.
- **MB-1/MB-2 placement + distributed forward**: `fruttyfly-hub::placement`
  розкладає популяції по ready-пірах (лаб `/api/lab/mesh` віддає мапу), а
  `fruttyfly mesh-forward` шле 105x105 матрицю propagate як один slab на
  популяцію, ганяє кожен slab окремою `weights_matvec` групою по пірах і
  збирає перевірені хабом partials локально; k-WTA + fire лишаються в мухи
  (живцем: 6/6 груп на #39/#45, max_err 0.0, spike-вектор ідентичний,
  34.5 s на розподілений тік). Block-лейн ще не може повертати значення (хаб
  зберігає лише max_err_model для block-задач).
- **MB-3 mesh tick + budget**: лаб-перемикач mesh-brain (`POST /api/lab/mesh`)
  і один mesh-тік (`POST /api/lab/mesh/tick`): підготовка під локом, раунд по
  хабу на `spawn_blocking`, застосування під локом, застарілий раунд
  відкидається. Core: `external_drive`/`finish_step` +
  `prepare_mesh_tick`/`complete_mesh_tick` (proof: розділений тік == звичайний).
  Честний бюджет `budget_ms` (типово 120 000) і stop-rule: два overrun або два
  провали вимикають mesh, далі локальні тіки (живцем: 34.6–43.3 s/тік =
  0.023–0.029 ticks/s, local_err 0.0; бюджет 1 s залатав mesh після двох
  раундів).
- **MB-4 сторінка**: панель Mesh brain - перемикач on/off, честні лічильники
  (last/mean ms, ticks/s, бюджет, раунди/ok/overruns, stop-latch), кнопка Mesh
  tick (один розподілений тік з mode/wall/local_err, кнопка вимкнена під час
  раунду) і список placement (популяція → пір). Wasm-панель не змінена й
  лишається локальним компаратором (у браузері: 0 console errors, UI-тік
  59.7 s = 0.017 ticks/s, local_err 0).

- **FF-38..FF-41 completeness band (2026-12-12)**: lab seed input +
  learning freeze toggle (`POST /api/lab/learning`), FlyWire subset import CLI
  (`fruttyfly connectome import-flywire`), research bench panel
  (`POST /api/lab/bench` → LearnBench/ForagingBench on `spawn_blocking`),
  connectome export + import validation (`/api/lab/connectome[/validate]`).
  Browser-verified live; 246 tests.
- **FF-42 checkpoint transfer (2026-12-12)**: `GET /api/lab/checkpoint` +
  `POST /api/lab/checkpoint/import` (`Organism::restore` validated) - the fly
  moves between sessions/machines, not only the server-side file.

- **FF-9 connectome import schema**: `fruttyfly-core::flywire` - owner
  decision (лише Zenodo connectivity, CC BY 4.0; анотації CC BY-NC не
  імпортуються), `FlywireSubset` (root ids + synapse counts), license-gate,
  валідація і `to_connectome_config(weight_per_synapse)` (паралельні рядки
  підсумовуються, `flywire:<root_id>` нейрони); 8 тестів, жодних даних у репо;
  рішення й схема - `docs/RESEARCH.md` §10.

## Наступні кроки (у порядку)

1. Немає відкритих тікетів - наступний бенд лише за owner-піком.

## Важливо

- MSYS2 bash, ніколи PowerShell; `unset RUSTUP_TOOLCHAIN` перед cargo.
- Не чіпати `S:/rust/GSV/target/live/`, `:8091`, токени, чужі репо.
- Хаб - fail-open: муха живе без нього.
- Детермінізм - контракт: жодного часу/OS-ентропії в `fruttyfly-core`.
- Біологічна чесність: спрощення документуються в `docs/RESEARCH.md`.
