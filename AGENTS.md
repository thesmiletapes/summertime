# AGENTS.MD: КОНТЕКСТ И ПРАВИЛА РАЗРАБОТКИ SUMMERTIME

Обязательный регламент для человека и ИИ-агента.

## 1. ПРОДУКТ И СТЕК

**`summertime`** - минималистичный lo-fi плагин (`warmth -> dust -> air -> wobble -> noise -> bloom -> out`) для Windows 11 (x64) в форматах **VST3 + CLAP**.

| Слой | Решение | Примечание |
| --- | --- | --- |
| Язык | Rust (stable) | Zero-alloc в `process()`, проверка через `assert_process_allocs` |
| Плагин-фреймворк | `nice-plug` (`RustAudio/nice-plug`, Codeberg) | Активный форк `nih-plug`; фиксируется по commit hash в `Cargo.toml` |
| GUI | `nice-plug-egui` (`egui::Painter`) | Окно `680x360`, строчный нейминг, умный repaint; `nih_plug_egui` не используется |
| DSP-ядро | Самописный крейт `summertime-dsp` | Pure Rust без GUI/DAW-зависимостей и без `rill-lofi` |
| Целевая DAW | FL Studio 2026 | `C:\Program Files\Image-Line\FL Studio 2026` |
| Лицензия | MIT (цель) / GPLv3 (fallback) | VST 3.8 SDK под MIT; финал зависит от аудита крейтов в Слайсе 5 |

Ключевые инженерные инварианты:

- В `process()` запрещены аллокации, блокировки, I/O и паники.
- Обязательна защита от денормалов: RAII-гард FTZ/DAZ (`core::arch::x86_64`) + явное зануление субнормалов в состояниях IIR/огибающей.
- В MVP нет текстовых полей (`TextEdit`): пресеты переключаются только кнопками `← [ название пресета ▾ ] →`.
- Все непрерывные параметры хоста без грубого `step_size`, а из GUI обновляются атомарно: `begin_set_parameter -> set_parameter_normalized -> end_set_parameter`.
- Кнопка `bypass` скрыта из UI; используется стандартный `BoolParam` с `.make_bypass()` для бесшовного байпаса средствами хоста.

## 2. КАРТА ДОКУМЕНТАЦИИ И СЛАЙСОВ

Разработка идет последовательно по релизам и слайсам внутри них:

- [MAIN-SPEC.md](docs/MAIN-SPEC.md) - финальное ТЗ `v0.1.0`, параметры, DSP-тракт, UX/UI и свод рисков.
- [ROADMAP.md](docs/ROADMAP.md) - дорожная карта пост-MVP релизов `v0.2.0` - `v0.4.0` (локальный файл, в `.gitignore`).

Локальные планы слайсов в `docs/slices/` (в `.gitignore`):

### РЕЛИЗ V0.1.0 (`DOCS/SLICES/SLICES-V0.1.0/`, ЗАВЕРШЕН)

1. [SLICE-01-ENV-AND-DSP-CORE.md](docs/slices/slices-v0.1.0/SLICE-01-ENV-AND-DSP-CORE.md) - среда Rust, линтеры, `summertime-dsp`, CLI для `.wav`, unit-тесты DSP.
2. [SLICE-02-PLUGIN-SHELL-AND-DAW-GATE.md](docs/slices/slices-v0.1.0/SLICE-02-PLUGIN-SHELL-AND-DAW-GATE.md) - каркас `nice-plug`, 20 параметров, сборка VST3/CLAP, gate в FL Studio 2026.
3. [SLICE-03-CUSTOM-UI-AND-SMART-REPAINT.md](docs/slices/slices-v0.1.0/SLICE-03-CUSTOM-UI-AND-SMART-REPAINT.md) - кастомный UI `680x360`, 6 модулей (`macro` + `mode` + `mix`), `out`, пружина 60 fps, умный repaint, HiDPI.
4. [SLICE-04-PRESETS-AND-PROFILING.md](docs/slices/slices-v0.1.0/SLICE-04-PRESETS-AND-PROFILING.md) - 10 встроенных пресетов, атомарный Undo, профилирование CPU `< 3%` и RAM `< 20` МБ.
5. [SLICE-05-VALIDATION-AND-RELEASE.md](docs/slices/slices-v0.1.0/SLICE-05-VALIDATION-AND-RELEASE.md) - `clap-validator`, VST3 `validator`, аудит лицензий, `README.md`, `.zip`-релиз.

### РЕЛИЗ V0.2.0 (`DOCS/SLICES/SLICES-V0.2.0/`)

1. [SLICE-01-MONO-AND-CHANNEL-LAYOUTS.md](docs/slices/slices-v0.2.0/SLICE-01-MONO-AND-CHANNEL-LAYOUTS.md) - раскладки `1 -> 1` (True Mono), `1 -> 2` и `2 -> 2`.
2. [SLICE-02-UX-PRESETS-BYPASS-AND-RESIZE.md](docs/slices/slices-v0.2.0/SLICE-02-UX-PRESETS-BYPASS-AND-RESIZE.md) - пользовательские пресеты `.json` (`rfd`), 6 `BoolParam` байпаса модулей, `lock out`, snap-ресайз, `Ctrl+Z`.
3. [SLICE-03-SITE-AND-WASM-MINI-DAW.md](docs/slices/slices-v0.2.0/SLICE-03-SITE-AND-WASM-MINI-DAW.md) - оптимизация `site/`, `summertime-wasm` + `AudioWorklet`, 4-дорожечная мини-DAW с моками и загрузкой аудио.
4. [SLICE-04-CI-LINTING-AND-AGENTS.md](docs/slices/slices-v0.2.0/SLICE-04-CI-LINTING-AND-AGENTS.md) - обновление `AGENTS.md`, линтеры `site/`, `.github/workflows/ci.yml` и `pages.yml`.

### РЕЛИЗ V0.3.0 (`DOCS/SLICES/SLICES-V0.3.0/`)

1. [SLICE-01-CROSS-PLATFORM-MACOS-AND-LINUX.md](docs/slices/slices-v0.3.0/SLICE-01-CROSS-PLATFORM-MACOS-AND-LINUX.md) - ARM64 `FPCR` FTZ, macOS Universal, Linux x64 (`PKGBUILD`, `.deb`, тарбол).
2. [SLICE-02-OS-INSTALLERS.md](docs/slices/slices-v0.3.0/SLICE-02-OS-INSTALLERS.md) - фасадные инсталляторы: Inno Setup `.exe`, macOS `.pkg`, Linux `install.sh`.
3. [SLICE-03-STRESS-FUZZ-AND-EDGE-CASES.md](docs/slices/slices-v0.3.0/SLICE-03-STRESS-FUZZ-AND-EDGE-CASES.md) - частоты `8..384 kHz`, буферы `1..8192`, фаззинг `NaN`/`Inf`, 16+ инстансов.
4. [SLICE-04-RELEASE-CI-CD-PIPELINE.md](docs/slices/slices-v0.3.0/SLICE-04-RELEASE-CI-CD-PIPELINE.md) - `.github/workflows/release.yml`, `cargo-deny`, `SHA256SUMS.txt`, draft GitHub Release.

### РЕЛИЗ V0.4.0 (`DOCS/SLICES/SLICES-V0.4.0/`)

1. [SLICE-01-IN-PLUGIN-UPDATE-CHECKER.md](docs/slices/slices-v0.4.0/SLICE-01-IN-PLUGIN-UPDATE-CHECKER.md) - ручная проверка обновлений по клику на `summertime` с предупреждением и жестким оффлайном по умолчанию.
2. [SLICE-02-PACKAGE-MANAGERS-AND-SITE.md](docs/slices/slices-v0.4.0/SLICE-02-PACKAGE-MANAGERS-AND-SITE.md) - `winget`, `AUR`, `Homebrew Cask` и раздел поддержки/матрицы на `site/`.
3. [SLICE-03-AUV2-WRAPPER-SPIKE.md](docs/slices/slices-v0.4.0/SLICE-03-AUV2-WRAPPER-SPIKE.md) - исследовательский spike по обертке `AUv2` через `clap-wrapper` (ADR).

**Правило перехода:** переход к следующему слайсу запрещен, пока не пройдены все автоматические и ручные проверки (Gate) текущего слайса.

## 3. СТИЛЬ КОДА, ДОКУМЕНТАЦИИ И ПРОСТОТА

- **Минимальное достаточное решение:** без лишних оберток, трейтов «на вырост», фич вне ТЗ и преждевременных оптимизаций.
- **Документация:** все заголовки Markdown (`#` .. `####`) пишутся **КАПСОМ**, файлы в `docs/` именуются в `SCREAMING-KEBAB-CASE.md`. Только факты и конкретика.
- **Правила оформления текста:**
  - **Тире:** запрещено использовать длинное тире (`—`) и среднее тире (`–`). Вместо них всегда используется дефис `-`.
  - **Кавычки:** запрещено использовать кавычки-ёлочки (`«` и `»`). Вместо них всегда используется прямая двойная кавычка `"`.
- **Конфиги линтеров:** [rustfmt.toml](rustfmt.toml), [clippy.toml](clippy.toml), [.markdownlint-cli2.jsonc](.markdownlint-cli2.jsonc).

## 4. ОБЯЗАТЕЛЬНАЯ ПРОВЕРКА ПЕРЕД КАЖДЫМ КОММИТОМ

Перед выполнением `git commit` агент обязан привести код и Markdown в порядок и убедиться, что проверки зеленые:

### ДЛЯ RUST-КОДА (НАЧИНАЯ СО СЛАЙСА 1)

```powershell
cargo fmt --all
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### ДЛЯ MARKDOWN (ПРИ ЛЮБОМ ИЗМЕНЕНИИ .MD)

```powershell
npx --yes markdownlint-cli2 --fix "**/*.md"
npx --yes markdownlint-cli2 "**/*.md"
```

## 5. ПРАВИЛА ОФОРМЛЕНИЯ КОММИТОВ

### 5.1. ФОРМАТ СООБЩЕНИЯ

```text
<type>(<scope>): <описание>
```

- `<type>` - строчными латинскими буквами из таблицы 5.2.
- `<scope>` - строчными латинскими буквами из таблицы 5.3.
- `<описание>` - краткий результат на русском языке, строчными буквами (кроме имен крейтов, структур, файлов и аббревиатур: `VST3`, `CLAP`, `FL Studio`, `DSP`, `FTZ`, `egui`, `Smoother`), без точки в конце.
- Буква `ё` запрещена - строго `е` (`переключение`, `сглаживание`, `объем`, `завершен`).
- Длина любой строки (заголовка и тела) - не более **72 символов**.
- Формулировка как факт: `добавлен`, `реализован`, `исправлена`, `вынесены`, `настроен`.
- Для ломающих изменений ставится `!` после scope и футер `BREAKING CHANGE:`.

### 5.2. ДОПУСТИМЫЕ ТИПЫ

| Тип | Назначение |
| --- | --- |
| `feat` | новая функциональность: DSP-модуль, параметр, виджет, пресет |
| `fix` | исправление бага, падения, денормала, артефакта в DAW |
| `refactor` | изменение структуры кода без смены внешнего поведения |
| `perf` | оптимизация CPU, RAM, repaint или SIMD/буферизации |
| `test` | добавление или доработка unit/CLI/интеграционных тестов |
| `docs` | `AGENTS.md`, `MAIN-SPEC.md`, `README.md`, спеки слайсов в `docs/` |
| `style` | форматирование (`cargo fmt`, `markdownlint-cli2 --fix`) без правки логики |
| `build` | `Cargo.toml`, `Cargo.lock`, бандлинг VST3/CLAP, `xtask` |
| `ci` | GitHub Actions, локальные скрипты проверок и валидации |
| `chore` | `.gitignore`, зависимости, конфиги линтеров, удаление мусора |

### 5.3. ДОПУСТИМЫЕ ОБЛАСТИ

| Scope | Назначение |
| --- | --- |
| `infra` | workspace, структура крейтов, конфиги сборки |
| `lint` | `rustfmt.toml`, `clippy.toml`, `.markdownlint-cli2.jsonc` |
| `dsp` | общее ядро `summertime-dsp`, буферы, `Dry Delay`, FTZ/DAZ, CLI |
| `warmth` | модуль сатурации (2x IIR) и авто-гейн |
| `wobble` | модуль wow & flutter и дробная линия задержки |
| `dust` | модуль сэмплер-кранча (bit-crush, SRR, пост-LPF) |
| `air` | динамический ВЧ-эксайтер и красящий фильтр (`fresh`, `silk`, `muff`) |
| `noise` | процедурный генератор шума (`tape`, `vinyl`, `pink`, `muff`) |
| `bloom` | модуль пространства (`room`, `hall`, `smile`, `shimmer`) |
| `master` | `out`, `bypass`, защитный лимит |
| `plugin` | интеграция `nice-plug`, экспорт VST3/CLAP, PDC, `assert_process_allocs` |
| `params` | таблица из 20 параметров, сглаживание, Hint Bar форматтеры |
| `presets` | таблица из 10 встроенных пресетов и атомарный сброс/выбор |
| `ui` | окно `680x360`, `egui::Painter`, ручки, пружина, умный repaint, HiDPI |
| `test` | тестовые сценарии, фикстуры, проверка валидаторов |
| `docs` | вся документация проекта |
| `ci` | пайплайны и скрипты прогона проверок |
| `release` | аудит лицензий, `.zip`-бандл, финальная упаковка |
| `sl-01` .. `sl-05` | закрытие или артефакты конкретного слайса |

Если затронуто несколько модулей, в `<scope>` ставится главный, остальные перечисляются в теле коммита.

### 5.4. АТОМАРНОСТЬ И АВТОНОМНАЯ РАБОТА АГЕНТА

- Один коммит - одно логически завершенное изменение (ориентир: до ~10 файлов и до ~300 строк).
- Запрещено смешивать типы: фича + рефакторинг, фикс + массовое форматирование, код + правка постороннего бага.
- Агент выполняет `git commit` **самостоятельно** после каждого рабочего шага, где сборка, линтеры и тесты проходят.
- Агент не предлагает текст коммита в чате вместо его выполнения (единственное исключение - прямой запрет пользователя на коммиты в текущей сессии).
- В отчете пользователю перечисляются уже сделанные коммиты: короткий hash и заголовок.
- Запрещено переписывать опубликованную историю (`--amend` на запушенных коммитах, `push --force`), коммитить `target/`, `*.vst3`, `*.clap`, `*.wav`, `.zip`, секреты.

### 5.5. ЭТАЛОННАЯ СТРУКТУРА И ПРИМЕРЫ

Для `feat`, `fix`, `refactor`, `perf` тело коммита обязательно:

```text
<type>(<scope>): <описание строчными без точки и без буквы ё>

- <область 1>: <конкретика изменений>
- <область 2>: <конкретика изменений>
- тесты и верификация: <фактический результат fmt, clippy, test, DAW>
```

Примеры:

```text
feat(warmth): добавлен модуль сатурации с 2x полифазным iir

- warmth: реализован апсемплинг, мягкий waveshaper и dc-blocker
- warmth: добавлен auto-gain и авто-байпас при warmth <= 0.001
- тесты и верификация: cargo fmt, clippy и 4 теста warmth прошли
```

```text
fix(dsp): добавлен ftz/daz гард для защиты от денормалов

- dsp: реализован raii-гард на базе core::arch::x86_64 в process
- dsp: добавлено зануление субнормалов в состояниях tpt svf
- тесты и верификация: тест dsp-01 подтвердил ноль субнормалов
```

```text
feat(plugin): подключен каркас nice-plug с экспортом vst3 и clap

- plugin: описаны 9 параметров и форматтеры для FL Studio Hint Bar
- ui: добавлено базовое окно nice-plug-egui 580x340 для проверки gate
- тесты и верификация: fl-01, fl-02 и fl-04 пройдены в FL Studio 2026
```

```text
docs(sl-01): добавлена спецификация первого слайса разработки

- docs: описаны задачи dsp-ядра, тест-кейсы и gate перехода
- тесты и верификация: markdownlint-cli2 завершился без ошибок
```

### 5.6. ЧТО ЗАПРЕЩЕНО В КОММИТАХ

- Неинформативные заголовки (`fix`, `wip`, `update`, `правки`).
- Точка в конце заголовка, заглавная первая буква описания, буква `ё`.
- Строки длиннее 72 символов, кириллица в `<scope>` и именах символов/файлов.
- Коммит с красным `clippy`, непройденным `cargo fmt --check` или ошибками `markdownlint-cli2`.
- Предложение сообщения коммита в тексте ответа вместо вызова `git commit`.
