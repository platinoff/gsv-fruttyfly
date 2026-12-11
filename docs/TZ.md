# ТЗ: gsv-fruttyfly

**Версія:** 0.2 (FF-1 brain core hardening) · **Дата:** 2026-12-09 ·
**Продукт:** `gsv-fruttyfly` · **Код:** `fruttyfly-*` · **Ліцензія:** MIT

## 1. Призначення

Створити цифровий організм-дрозофілу, який (а) має спайковий мозок із
асоціативним навчанням, (б) вбудований у тіло і простий світ, (в) під'єднаний
**дротами** до GSV-хаба і mesh-пристроїв через реальні API, і (г) дає
спостережувану лабораторію (web + CLI + console), де видно, чому і як він
вчиться та які можливості екосистеми використовує.

Це дослідницький інструмент і демонстратор mesh-взаємодії, **не** продукт
LLM-інференсу і **не** повна симуляція мозку мухи.

## 2. Терміни

| Термін | Значення |
|---|---|
| LIF | leaky integrate-and-fire нейрон |
| KC | Kenyon cell, нейрон грибоподібного тіла |
| MBON | mushroom body output neuron |
| DAN | dopaminergic neuron |
| k-WTA | k-winners-take-all, розріджений код |
| eligibility trace | Hebbian-слід синапсу (pre × post) |
| трифакторне правило | eligibility × dopamine × швидкість |
| affordance | можливість GSV, яку муха може обрати |
| дріт | один реальний REST-виклик до хабa |
| mesh-пір | браузер/телефон/ПК, що рахує WGSL-шарди хабa |

## 3. Функціональні вимоги

| ID | Вимога | Стан FF-0 |
|---|---|---|
| **R1 Організм** | Детермінований від сіда організм: однаковий сід → однакові схеми, спайки, траєкторія, навчання | ✅ `same_seed_same_trajectory` |
| **R2 Мозок** | 105 нейронів, 7 популяцій (16 sensory, 64 KC, 8 MBON, 4 DAN, 1 APL, 8 compass, 4 motor), розріджений кодувальний шар 8/64, моторний вихід; per-population LIF-параметри; spike-raster ring; JSON import/export коннектому | ✅ FF-1: `population_params_are_finite_and_role_specific`, `raster_records_recent_steps`, `json_roundtrip_keeps_topology` |
| **R3 Навчання** | Трифакторна пластичність KC→MBON; дофамін = RPE від baseline, розподілений по MBON-компартментах; варіанти eligibility (Hebbian trace / STDP-вікно); політика affordances; контрольований бенчмарк «навчання vs заморожений контроль» | ✅ FF-2 (95 core-тестів) |
| **R4 Тіло і світ** | 2D-арена, odor-плюми, поїдання їжі, енергія, курс | ✅ `body` + `world` тести |
| **R5 Чекпойнти** | JSON save/load **повного** стану симуляції v2 (ваги, мембранні потенціали, останні спайки, дофамін мозку, plasticity-сліди, тіло, світ, політика, baseline, статистика, RNG) | ✅ `checkpoint_reproduces_the_next_tick_exactly` |
| **R6 CLI** | `fruttyfly run | train | mesh | lab | connectome | fly`, `--hub`, `--seed`, `--json` | ✅ |
| **R7 Веб-лабораторія** | Loopback HTTP `:9781`: `/`, `/app.js`, `/health`, `/api/lab/{state,console,mesh,tick,train,stimulus,reset}` | ✅ 11 lab-тестів + live curl |
| **R8 Дроти** | Hub-клієнт: health, mesh, join, enqueue, poll, weights chunk, register_tensor, weights_matvec; транспорт-шов для тестів | ✅ 19 hub-тестів |
| **R9 Mesh-обчислення** | Реальний dispatch шару KC→MBON через `weights_matvec` (upload → register → enqueue → result) | ⬜ FF-5 |
| **R10 WASM** | Raw-ABI wasm-мозок (`ff_init/ff_step/ff_state_json/ff_state_len`), збірка `cargo xtask wasm` | ✅ крейт+збірка (поточний розмір у HANDOFF); інтеграція в сторінку = FF-7 |
| **R11 Консоль** | Кожна подія навчання/рішення видима: meal, tick, train, stim, mesh | ✅ ring 400 рядків |
| **R12 Affordances** | Політика над `mesh-compute`, `vision-feed`, `ui-panel`, `console-log`, `checkpoint`; журнал виборів | ✅ |

### R9 детально (наступний бенд, контракт уже зафіксований)

1. Взяти матрицю `W` (KC→MBON, `rows × cols`, f32 LE).
2. Порізати на чанки (≤ 4 MiB) → `POST /api/wgpu/weights/chunk {data_b64}` →
   отримати 64-hex ключі (SHA-256 вмісту).
3. `POST /api/wgpu/weights/register_tensor {tensor:"fruttyfly.kc_mbon", dims:[rows,cols], chunks:[...]}`.
   Сума байтів чанків мусить дорівнювати `rows*cols*4`.
4. `POST /api/wgpu/task/enqueue {op:"weights_matvec", tensor, shards, x:[f32 cols]}`.
5. Дочекатись результату (`poll` / `GET /api/wgpu/task/result?group=`) і
   порівняти з локальним `W·x` (максимальна похибка - метрика бенда).

## 4. Нефункціональні вимоги

| ID | Вимога |
|---|---|
| **N1 Rust-first** | Rust 95-100% коду; UI - тонка HTML/JS-обгортка; жодного npm-білда |
| **N2 Формати** | Лише `.rs`, `.md`, `.mdc`, `.json`, `.js`, `.wasm` + `.html/.css` як UI-glue; **без Python/Node** |
| **N3 Детермінізм** | `fruttyfly-core` не читає час/OS-ентропію; сід керує всім |
| **N4 Fail-open хаб** | Недоступний хаб → локальна муха працює, лаб показує помилку, CLI повертає `Result` |
| **N5 Обмежені ресурси** | Консоль ring 400; ≤1000 тіків на HTTP-виклик; чанки ≤16 MiB (ліміт хабa) |
| **N6 Безпека** | Без секретів у дереві; лаб loopback за замовчуванням; MCP лише folder-scope; без тунелів; `:8091` не чіпати |
| **N7 Гейти** | `cargo fmt --all -- --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test` (178) · `cargo xtask wasm` · `fruttyfly bench` · `fruttyfly learn-bench` · `fruttyfly foraging-bench` · `fruttyfly mesh --join` · `fruttyfly mesh-compute` · `fruttyfly lab` |

## 5. Архітектура

```
fruttyfly-core    (serde only)  brain · body · world · learning · organism · checkpoint
      ▲                ▲
      │                │
fruttyfly-hub     fruttyfly-lab ──► fruttyfly-cli (bin `fruttyfly`)
(ureq, base64,        (axum, tokio)
 sha2)                    │
                          ▼
                    fruttyfly-wasm (cdylib, raw ABI)  ◄── web/app.js
```

- `core` не знає про мережу. `hub` - єдиний сокет-код (`HubTransport`).
- `lab` віддає JSON + сторінку; сторінка опитує API, без фреймворків.
- `cli` - тонкий диспетчер; жодної логіки симуляції.
- `wasm` - той самий `core` у браузері, ABI без wasm-bindgen.

Деталі модулів і потоків даних - [`ARCHITECTURE.md`](ARCHITECTURE.md).

## 6. Протоколи

### 6.1 GSV hub REST (реальний контракт хабa `:9999`)

| Виклик | Тіло запиту | Відповідь (важливі поля) |
|---|---|---|
| `GET /api/health` | - | health JSON |
| `GET /api/wgpu/mesh` | - | `{ok, peers:[{peer_id,adapter,device_class,alive,ready,age_secs,lease_until}], queued, claimed, done, failed, lease_secs, poll_secs, capability, quotas, best_peer, groups, tasks}` |
| `POST /api/wgpu/peer/join` | `{adapter, ua, device_class, cores, device_memory}` | `{ok, peer_id, reused_peer, poll_secs, lease_secs}` |
| `POST /api/wgpu/task/enqueue` | `{op, ...}`; для `weights_matvec`: `{op, tensor, shards, x[]}` або `x_spec:"onehot:<i>:<len>"` | група завдань; `rows % shards == 0`; `x.len == cols` |
| `POST /api/wgpu/task/poll` | `{peer_id}` | `{ok, task: {...}|null, over_quota?}` |
| `POST /api/wgpu/task/result` | результат шарда | верифікація хабом |
| `POST /api/wgpu/weights/chunk` | `{data_b64}` | `{key(64-hex sha256), bytes}` |
| `GET /api/wgpu/weights/chunk?key=` | - | `{ok, key, data_b64}` |
| `GET /api/wgpu/weights/chunk/raw?key=` | - | octet-stream + `x-gsv-key` |
| `POST /api/wgpu/weights/register_tensor` | `{tensor, dims:[rows,cols], chunks:[64-hex]}` | ok; сума байтів == `rows*cols*4` |

Підтримувані mesh-операції: `matmul64`, `matvec`, `matvec_shard`, `mlpblock`,
`layernorm`, `softmax`, `minilm`, `weights_matvec`, `weights_matvec_block`.

Безпека: тільки loopback/LAN цього боксу; жодних токенів у дереві; хаб
sandbox - цей репозиторій GSV.

### 6.2 Web lab API (`fruttyfly-lab`, `:9781`)

| Метод/шлях | Тіло | Відповідь |
|---|---|---|
| `GET /` | - | сторінка лабораторії |
| `GET /app.js` | - | JS-glue |
| `GET /health` | - | `{ok, product:"gsv-fruttyfly", version, role}` |
| `GET /api/lab/state` | - | повний знімок (fly, brain, learning, policy, stats, world, last) |
| `GET /api/lab/console?since=N` | - | `{ok, lines:[{seq,tick,level,msg}], next}` |
| `GET /api/lab/mesh` | - | проксі до хабa, fail-open `{ok:false, error}` |
| `POST /api/lab/tick` | `{steps}` | `{ok, ticks, last}` |
| `POST /api/lab/train` | `{ticks}` | `{ok, episode}` |
| `POST /api/lab/stimulus` | `{reward}` | `{ok, dopamine}` |
| `POST /api/lab/reset` | `{seed?}` | `{ok, seed}` |

Межа: лаб за замовчуванням слухає `127.0.0.1`; `--allow-lan` - явний owner-крок.

### 6.3 WASM ABI (`fruttyfly-wasm`)

```
ff_init(seed: u32)                  -> ()
ff_step(steps: u32)                -> f32   // остання винагорода, -1 до init
ff_state_json()                    -> *const u8
ff_state_len()                     -> u32
```

Пам'ять: вказівник валідний до наступного `ff_state_json`. Без wasm-bindgen.

### 6.4 Чекпойнт (JSON, версія 2)

`{version:2, seed, tick, kc_mbon[512], brain{net{states[],last_spikes[]},dopamine},
body{x,y,heading,energy}, world{...}, rule{...}, policy{...},
baseline{mean,alpha}, stats{...}, rng_state, current_affordance,
learning_enabled}`

Відновлення: `Organism::restore` валідовує версію, довжину ваг і форму
мозкового стану. Відновлена муха відтворює **наступний тік точно** (тест
`checkpoint_reproduces_the_next_tick_exactly`).

## 7. Конфігурація за замовчуванням

| Параметр | Значення |
|---|---|
| Хаб | `http://127.0.0.1:9999` |
| Порт лаби | `9781` |
| Сід | `7` |
| Розмір світу | арена `[-1,1]²`, 3 їжі, 2 odor-канали |
| KC sparse | 8 з 64 |
| Консоль | 400 рядків |
| Тіків на виклик | ≤1000 |

## 8. Критерії приймання FF-0

1. `cargo fmt --all -- --check` - чисто.
2. `cargo clippy --all-targets -- -D warnings` - 0 попереджень.
3. `cargo test --workspace` - **101 тест, 0 падінь**.
4. `cargo xtask wasm` - ненульовий артефакт `web/fruttyfly_wasm.wasm`.
5. `cargo run -p fruttyfly-cli -- lab --port 9781` - `GET /health`,
   `/api/lab/state`, `/` віддають 200 (перевірено live 2026-12-09).
6. Рядок у `S:/rust/GSV/docs/gsv/PRODUCTS.md` + папка у `gsv.code-workspace`.
7. Документи: README, CONCEPT, TZ, RESEARCH, ARCHITECTURE, PLAN, HANDOFF, NEXT.
8. Тікети FF-0…FF-10 на борді хабa.

## 9. Не-цілі

- Повна копія конектому FlyWire або поведінкова симуляція мухи рівня статті.
- LLM-інференс, зображення→відповідь, будь-які quality-claims.
- Заміна rusty-engine / llama-rs / GSV-WGPU.
- Піднімання `:8091`, тунелів, User-scope MCP.
- Мобільний застосунок чи npm-збірка UI.

## 10. Ризики

| Ризик | Мітигація |
|---|---|
| LIF-контури схильні недозбуджуватись (бачили на практиці) | явні тести активності KC/MBON; параметри в коді задокументовані |
| Mesh може бути недоступним під час демо | fail-open: локальний CPU-backend завжди живий |
| Реальний конектом - ліцензійні обмеження (FlyWire CC BY-NC 4.0) | owner-рішення FF-9: лише connectivity CC BY 4.0 (Zenodo 10676866); анотації CC BY-NC не імпортуються; жодних даних у репо |
| RAM боксу ~8 GiB | маленькі залежності, `incremental=false`, debug=1 |
| Черговий CRLF-шум у AGENTS.md | не чіпати чужі файли «для порядку» |
