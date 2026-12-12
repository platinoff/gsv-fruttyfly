# NEXT_SESSION_PROMPT - gsv-fruttyfly

Ти продовжуєш продукт **gsv-fruttyfly** (цифрова дрозофіла в екосистемі GSV).

## Старт

1. Прочитай глобальне: `S:/rust/GSV/AGENTS.md` + `docs/gsv/GSV_AGI_PATH.md`.
2. Прочитай локальне: `AGENTS.md`, `docs/HANDOFF_NEW_SESSION.md`, `docs/PLAN.md`.
3. S0: диск, `git fetch`, `git status -sb`, `git log -1 --oneline` у цьому репо.
4. Борд: `gsv_tickets` з `product=gsv-fruttyfly` → відкритих тікетів немає;
   наступний бенд - за оновленою чергою в
   [`TUNING_RESEARCH_2026-12-12.md`](TUNING_RESEARCH_2026-12-12.md) §5
   (FF-34 value-ordered fallback · FF-35 чесна нагорода · FF-36 page 3 епізоди ·
   FF-37 повторний вимір): створити тікет, заклеймити, один слайс на коміт.

## Середовище

```bash
export PATH="/c/Users/plati/.cargo/bin:$HOME/.cargo/bin:/ucrt64/bin:/usr/bin:$PATH"
unset RUSTUP_TOOLCHAIN CARGO_TARGET_DIR
cd /s/rust/gsv-fruttyfly
cargo xtask verify
```

MSYS2 bash only. Не чіпай `:8091`, токени, `S:/rust/GSV/target/live/`, інші
продукти. Хаб `127.0.0.1:9999` - fail-open.

## Межі

- Rust-first, без Python/Node/npm.
- `fruttyfly-core` без мережі й без годинника (детермінізм).
- Біологічні спрощення - в `docs/RESEARCH.md`, без quality-claims.
- Один продукт на коміт; не `git add -A`.
