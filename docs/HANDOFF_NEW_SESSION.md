# gsv-fruttyfly - HANDOFF_NEW_SESSION

## Банда T8 2026-12-28 — cargo-deny 0.22.3 scope pin (Muse Linux)
- **База:** `main` `d9113f1` (remote звірено ls-remote перед бандою; гілки `band/t8-cargo-deny` у remote не було). Одна банда — один коміт, доставка snapshot-push: `band/t8-cargo-deny` → той самий snapshot у `main`.
- **Суть:** cargo-deny 0.22.0 звузив дефолт `advisories.unmaintained` з `all` до `workspace` і додав `unsound` з дефолтом `workspace`. У `deny.toml` тепер явно `unmaintained = "all"` + `unsound = "all"` з обґрунтуванням і піном інструмента 0.22.3 (`cargo install cargo-deny --version 0.22.3 --locked`), як у GSV/ORR_DESKTOP/LinFS/rebook. Політику не послаблювали, ignore не додавали.
- **Виміряно до/після (cargo-deny 0.22.3, обидва графи):** до — windows-gnu і linux-gnu `advisories ok` (0 знахідок); після піна — так само `advisories ok` на обох: 0 unmaintained, 0 unsound, 0 vulnerability, 0 yanked. Пін нових знахідок не відкрив. `check licenses bans` — `bans ok, licenses ok` на обох графах до і після (лише duplicate-version warnings і 1 unmatched-allowance на граф).
- **Механіка gate без змін:** deny-крок `cargo xtask gate` — licenses+bans hard по обох графах, advisories видимі, блокування за rustsec/OSV радаром (SECURITY.md оновлено цифрами). Gate тепер друкує версію cargo-deny проти піна 0.22.3 і попереджає при розбіжності (не фейлить; відсутній cargo-deny — як і раніше гучний SKIP). Контрактний тест `deny_toml_pins_advisory_scope_all` у fruttyfly-xtask пінить обидва рядки політики і пін версії.
- **Gate Linux** (`RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`, windows-gnu пін у rust-toolchain.toml не чіпали): `cargo xtask gate` PASS 210.19s холодний / 8.40s теплий — fmt PASS, clippy PASS (`--all-targets -D warnings`), тести 250 passed / 0 failed / 0 ignored, deny PASS обидва графи (cargo-deny 0.22.3 pinned), ratio 95.40% (gate ≥ 95%).
- **Windows/MSYS2 приймання (не перевірялось на Linux):** у MSYS2 bash `unset RUSTUP_TOOLCHAIN`, `cd /s/rust/gsv-fruttyfly`, `git fetch origin && git checkout main && git status -sb`, потім `cargo xtask gate`. Очікувано: той самий PASS; якщо cargo-deny на боксі іншої версії — gate попередить про пін 0.22.3, але не впаде; якщо cargo-deny нема — SKIP, як раніше.
- **Що лишилось:** T8 по екосистемі після цієї банди — 5 доступних (poolAI, telenetis, llama-rs, rusty-engine, adoreble_wifi; adoreble пропущено через його AGENTS «Never GitHub MCP without owner instruction»), owner-gate/read-only 6 не чіпали, RS27-5 не перевідкривали. У fruttyfly відкриті рішення власника без змін: токен у URL (SECURITY п.2), банда 4 покращень placement/probe/upload/gather, sccache/nextest/lld, cargo-audit у CI.

## 2026-12-22 (SubQ Windows): `topcoat-ui` flipped to default
- `fruttyfly-lab`: `topcoat-ui` тепер у `default` (Topcoat outer на `/`, axum lab inside via `TowerRoute`); `<html lang="en">` збережено.
- Parity-контракти в `topcoat_ui::tests`: head/body `/` збігаються з axum-сторінкою, `/health` і `/app.js` проходять через Topcoat до axum.
- `cargo xtask gate` PASS 112.37s (fmt/clippy/test/deny/ratio 95.38%).

## Приймання `linux-port` 2026-12-20 (SubQ Windows, MSYS2): MERGED
- `linux-port` (snapshot `7771c20`: Muse 2026-12-18..20 — cursor rules, deny.toml, README/SECURITY/SVG, xtask gate, OpenCode V2) → `main` merge `7ff944f` (`--no-ff`). `linux-port` видалено локально й на remote.
- Windows-гейт `cargo xtask gate`: **PASS 129.96s** — fmt PASS 3.22s · clippy PASS 38.12s (`--all-targets -D warnings`) · test PASS 66.47s (**247 passed / 0 failed**: cli 13 + core 130 + hub 43 + lab 54 + wasm 7) · deny PASS 22.15s обидва графи (windows-gnu + linux-gnu: `bans ok, licenses ok`) · ratio PASS 95.34% (gate ≥ 95%).
- RS27-5 / owner-рішення не чіпалися.

## OpenCode V1→V2 config банда 2026-12-20 (Muse Linux)
- Кореневий `opencode.json` переведено з V1 на native V2 (як LinFS/telenetis/llama-rs/rebook): `skills.paths` → `skills` масивом, плоский `mcp.gsv_mcp_openbot` → `mcp.servers.gsv_mcp_openbot`. Значення і Windows-шляхи дослівно ті самі: instructions `S:/rust/GSV/AGENTS.md` → `AGENTS.md` → `docs/NEXT_SESSION_PROMPT.md`, skills `S:/rust/GSV/.agents/skills`, MCP local `S:/rust/GSV/target/live/gsv-mcp.exe --repo-root S:/rust/GSV`, `cwd` `S:/rust/GSV`. Тільки формат; локальних OpenCode-плагінів нема (`.opencode/` відсутній), код не чіпався. JSON валідний.
- Гейт Linux (override `RUSTUP_TOOLCHAIN=stable`, пін не чіпали): `cargo xtask gate` PASS total 14.10s — fmt PASS 0.56s, clippy PASS 0.99s, тести 247/0 (9.24s), deny ok/ok обидва графи (3.19s, лише unmatched-allowance warnings), ratio 95.34% PASS (0.12s).
- SubQ при прийманні `linux-port`: MSYS2-гейт `cargo xtask gate` під Windows (`unset RUSTUP_TOOLCHAIN`, `cd /s/rust/gsv-fruttyfly`), перезапустити OpenCode (конфіг читається на старті) і перевірити, що skills GSV-кіта і `mcp.servers.gsv_mcp_openbot` піднялись. Відкриті рішення власника без змін: токен у URL (SECURITY п.2), банда 4 покращень placement/probe/upload/gather, sccache/nextest/lld.

## Cursor rules банда 2026-12-19 (Muse Linux)
- Додано власні мінімальні `.cursor/rules/`: `fruttyfly-session.mdc` (alwaysApply: MSYS2/Windows-gnu без хардкоду версії, без npm, одна банда/один коміт, гейт однією командою `cargo xtask gate`, handoff у тому ж коміті) і `fruttyfly-rust-wasm.mdc` (Rust-first/wasm raw ABI, CPU-мозок свідомо без wgpu, детермінізм core, CSPRNG LAN-токен, ratio впритик, профіль слабкого заліза не чіпати). Generic GSV-кіт не копіювали — це забороняє AGENTS.md проєкту.
- Гейт Linux (override `RUSTUP_TOOLCHAIN=stable`, пін не чіпали): fmt PASS 0.26s, clippy PASS 0.22s, тести 247/0 (7.13s), deny ok/ok обидва графи (3.70s), ratio 95.34% PASS, total 11.40s.
- SubQ при прийманні `linux-port`: MSYS2-гейт `cargo xtask gate` під Windows, далі merge за кроками нижче. Відкриті рішення власника без змін: токен у URL (SECURITY п.2), банда 4 покращень placement/probe/upload/gather, sccache/nextest/lld.

## Dep-health банда 2026-12-18 (Muse Linux)
- Додано `deny.toml` за зразком GSV (включно з openssl-баном). Перевірено після LAN-банди: `cargo deny --target x86_64-pc-windows-gnu|x86_64-unknown-linux-gnu check licenses bans` = ok/ok на обох графах (лише unmatched-allowance warning Zlib на linux).
- LICENSE (MIT) уже був. Власнику: нічого нового; Windows-гейт SubQ при прийманні гілки.

## LAN-банда 2026-12-18 (Muse Linux, ця гілка)
- Авто-токен LAN-лаби: 128 біт OS CSPRNG (`getrandom 0.3`, уже був у lock-графі) замість час+pid; fail-closed без ентропії. `require_token` — constant-time compare. SECURITY.md п.1 і п.3 закрито.
- Гейт Linux: fmt чисто, clippy `-D warnings` 0, тести 247/0, ratio 95.31% (`cargo xtask loc`).
- Власнику: токен у URL (п.2 SECURITY) лишився — header-форма вже є; прибирати query-форму чи ні — його рішення. Банда 4 покращень placement/probe/upload/gather досі чекає дозволу.

## 🔴 ПРИЙМАННЯ 2026-12-18 — Muse (Linux) → SubQ (Windows S:/rust)

Власник скаже: **«продовжуй згідно планів»** — це і є інструкція прийняти цю гілку.
Автор роботи нижче: **Muse у Linux** (2026-12-18), Windows-збірка НЕ перевірялась — її перевіряє **SubQ під Windows**.

- **Гілка:** `linux-port` поверх `main`; пуш у GitHub заблокований, доки власник не вибере репозиторії для GitHub App (403 Resource not accessible by integration). Коли гілка з'явиться на remote — `git fetch origin && git checkout linux-port`.
- **Коміти Muse (від бази до HEAD, без цього handoff-коміту):**
  - `676607b` deps micro patch bump x10 precise
  - `86b7c99` SVG hero/architecture, README, SECURITY
- **Що зроблено:** верифікація зелена; аудит мухи: wgpu свідомо нема, мозок CPU 71µs, fallback зразковий. Знайдено 4 покращення без нових залежностей (placement сліпий до сили піра; probe завищує mflops у iters²; повторні аплоади чанків ваг; послідовний gather) — банда НЕ зроблена, чекає прямого дозволу власника на збірку/тести/git у цьому дереві.
- **Гейт на Linux (Muse):** 246/0 тестів, clippy -D warnings чисто, ratio 95.30% (запас тонкий).
- **Ризики саме Windows-збірки:** Windows збірка/тести; ratio 95.30% впритик — SVG/docs не рахувати в код, не додавати не-Rust.
- **Наступні банди за планом:** після дозволу власника — банда 4 покращень placement/probe/upload/gather; вгадуваний авто-токен з часу+pid (SECURITY.md).

**Кроки приймання SubQ (MSYS2 bash, канон):**
```bash
export PATH="/c/Users/plati/.cargo/bin:$HOME/.cargo/bin:/ucrt64/bin:/usr/bin:$PATH"
unset RUSTUP_TOOLCHAIN  # rust-toolchain.toml пінить stable-x86_64-pc-windows-gnu; ${USER} в MSYS порожній
cd /s/rust/gsv-fruttyfly
git fetch origin && git checkout linux-port && git status -sb
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
# ratio: канонічний loc-audit проєкту/GSV --stretch-96, де він є
git checkout main && git merge --no-ff linux-port
git push origin main && git branch -d linux-port && git push origin --delete linux-port
```

**Критерії готовності приймання:** MSYS2-гейт зелений на Windows, merge у базову гілку, гілку `linux-port` видалено локально й на remote, цей handoff оновлено одним рядком про merge (дата, merge-коміт). Якщо гейт червоний — не мерджити, зафіксувати першу помилку тут і окремою бандою фіксити; Windows-гілки коду не переписувати заради Linux.
**Не чіпати без власника:** RS27-5 рішення, owner-gate проєкти, секрети/`.env*`/`data/*`, `git add -A` заборонено.

---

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

## Gate + швидкість збірок (2026-12-18, Muse Linux -> SubQ Windows)

- **Одна команда банди: `cargo xtask gate`** = fmt `--check` -> clippy
  `--all-targets -D warnings` -> `cargo test --workspace` -> cargo-deny
  licenses+bans (обидва графи з deny.toml) -> ratio >= 95%. Fail-fast,
  таймінг кожного кроку, ненульовий exit на першому FAIL. `verify`
  лишається швидким циклом без deny/ratio. Якщо cargo-deny на боксі нема -
  крок друкує гучний `SKIP` і гейт не падає (інсталяція = рішення власника);
  коли є - вердикт жорсткий.
- Linux-доказ (4 CPU, теплий target): fmt 0.25s, clippy 6.91s, test 30.10s
  (247 тестів), deny 6.50s (ok/ok обидва графи), ratio 95.34% PASS,
  **total 43.78s**.
- **Профіль не чіпали - він уже правильний, і це виміряно.** dev/test
  `incremental=false, debug=1` (TZ: RAM боксу ~8 GiB). A/B на Linux, чистий
  `cargo test --no-run` у свіжому target: поточний профіль 99.4s / target
  477 MB, touch core -> rebuild 24.9s; з `CARGO_INCREMENTAL=1`: чиста
  140.8s (+42%), target 646 MB (+35%), touch 20.8s (-17%). Incremental
  виграє лише всередині одного крейта, а touch core все одно перезбирає
  downstream; на слабкому залізі + RAM/диск не окупаються. Wasm-профіль
  не чіпали.
- **Не вмикати без власника** (потребують інсталяції на його машині):
  - `sccache` - інкрементальні крейти й bin/proc-macro не кешуються;
    fruttyfly з incremental=false до нього готовий, виграш - чисті збірки
    й спільні залежності між сусідніми проєктами, не щоденний touch-цикл.
  - `cargo-nextest` - офіційні бенчі 1.37-3.38x лише на прогоні тестів
    (16 ядер, без збірки); doctests не вміє (окремо `cargo test --doc`),
    на Windows spawn процесів повільний. Наш test-крок теплим - 30s,
    здебільшого компіляція.
  - `mold` - ELF-only, COFF/Windows не вміє взагалі; на Linux x86_64
    rustc >= 1.90 і так лінкує bundled rust-lld. Для windows-gnu єдиний
    кандидат - lld (MinGW), але заміна лінкера = рішення власника з
    виміром link-кроку до/після.
- `codegen-units`/`split-debuginfo` не чіпати: дефолти (16 без
  incremental) збалансовані для слабкого заліза, split-debuginfo
  платформозалежний і без виміряного виграшу ризикує windows-gnu DWARF.
  Якщо лінк впирається в RAM - `CARGO_BUILD_JOBS=2`, а не профілі.
