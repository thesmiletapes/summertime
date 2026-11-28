# СЛАЙС 1 (E0): СРЕДА RUST, ЛИНТЕРЫ И DSP-ЯДРО

**Цель:** развернуть воспроизводимую среду сборки и линтинга Rust, реализовать автономную библиотеку `summertime-dsp` и проверить звучание, задержку и числовую стабильность через CLI-прогон `.wav` до интеграции с DAW.

---

## 1. ГРАНИЦЫ СЛАЙСА

**Входит:**

- Установка `rustup` (stable MSVC x64), `rustfmt`, `clippy` и Visual Studio Build Tools (на старте `rustc`/`cargo` отсутствуют в `PATH`).
- Инициализация Cargo workspace: `crates/summertime-dsp` и `crates/summertime-cli`.
- Конфигурация `[workspace.lints]` в корневом `Cargo.toml` под [rustfmt.toml](../../rustfmt.toml) и [clippy.toml](../../clippy.toml).
- Реализация 5 DSP-модулей (`Warmth`, `Wobble`, `Dust`, `Air`, `Noise`), `Dry Delay Compensation`, `Mix`, `Out Gain`, `Bypass`, сглаживания `Smoother` и RAII-гарда FTZ/DAZ (`core::arch::x86_64`).
- CLI-утилита прогона тестовых `.wav` (offline render с заданными параметрами).

**Не входит:** `nice-plug`, GUI, VST3/CLAP-бандлы, пресеты плагина.

---

## 2. ИНЖЕНЕРНЫЕ ТРЕБОВАНИЯ И РЕШЕНИЯ

1. **Zero-alloc в обработке:** все буферы (`Dry Delay`, линия задержки `Wobble`, оверсэмплер) выделяются в `prepare(sample_rate, max_block_size)`. Метод `process()` не использует `Vec::push`, `Box`, форматирование и паники.
2. **Защита от денормалов (R-04):**
   - Собственный RAII-гард FTZ/DAZ (~12 строк на `core::arch::x86_64`, `_mm_getcsr`/`_mm_setcsr` с битами `0x8040`, восстановление в `Drop`) без внешних крейтов.
   - Явный flush субнормалов (`if v.abs() < 1e-20 { 0.0 }`) в состояниях IIR-фильтров, DC-blocker и envelope follower.
3. **PDC и фазовая целостность:** базовая задержка `Wobble` (`~4–6 мс`) округляется до целого числа сэмплов `latency_samples(sample_rate)` и ровно на столько же сдвигается `Dry Delay Compensation`.
4. **Pure Rust:** отказ от `rill-lofi`. Для тестов и CLI допускается легкий WAV I/O крейт (например, `hound`) только в `summertime-cli` / `dev-dependencies`, но не в runtime `summertime-dsp`.

---

## 3. ЗАДАЧИ РЕАЛИЗАЦИИ

1. Установить Rust toolchain (`rustup`, stable-x86_64-pc-windows-msvc, `clippy`, `rustfmt`).
2. Создать workspace `Cargo.toml` с `[workspace.lints.clippy]` (`all = "warn"`) и каркас `summertime-dsp` + `summertime-cli`.
3. Реализовать `Smoother`, `FtzDazGuard` и `DryDelay`.
4. Реализовать `Warmth` (2x полифазный IIR, асимметричный waveshaper, DC-blocker, RMS auto-gain, авто-байпас при `<= 0.001`).
5. Реализовать `Wobble` (Catmull-Rom delay line, Wow `0.4–1.2 Hz`, Flutter `5–8 Hz` + микро-AM, экспоненциальная кривая).
6. Реализовать `Dust` (soft quantization, дробный SRR, адаптивный пост-LPF `6–12 kHz`).
7. Реализовать `Air` (центр — байпас; влево — TPT SVF LPF 12 dB/oct; вправо — High-Shelf `8–10 kHz` + ослабление `250–350 Hz`).
8. Реализовать `Noise` (процедурный стерео `Tape` / `Vinyl` + envelope follower) и `Master` (`Mix`, `Out Gain`, защитный лимит, `Bypass`).
9. Собрать `summertime-cli` для пакетного рендера `.wav` (drums, rhodes, guitar, bass) и субъективной проверки звука.

---

## 4. ТЕСТ-КЕЙСЫ

| ID | Приоритет | Тип | Проверка и шаги | Ожидаемый результат |
| --- | --- | --- | --- | --- |
| **SL1-TC-01** | P0 | Авто | Запустить `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. | Код возврата `0`, 0 предупреждений. |
| **DSP-01** | P0 | Unit | Подать импульс/синус, затем 2 сек нулей (`0.0`) при активных `Warmth`, `Air`, `Noise`. Проверить все внутренние состояния фильтров и огибающей. | Ни одно состояние не является субнормалом (`!v.is_subnormal()`), выход сходится к `0.0`. |
| **DSP-02** | P1 | Unit | Подать экстремальные буферы (`+-10.0`, `1e-30`, клиппированный шум) при всех модулях на `100%` и `Out = +12 dB`. | На выходе ноль `NaN`/`Inf`, амплитуда ограничена защитным лимитом. |
| **SL1-TC-02** | P0 | Unit | Подать дельта-импульс при `Wobble = 0%` и `Mix = 50%` (44.1 / 48 / 96 kHz). | `Dry` и `Wet` приходят в один и тот же сэмпл (`latency_samples`), без двоения импульса. |
| **SL1-TC-03** | P1 | Unit | Проверить `Warmth = 0.0` (бит-точный байпас с учетом PDC) и `Warmth = 0.5 / 1.0` на синусе 1 kHz. | Появляются четные и нечетные гармоники, RMS-прирост компенсирован в пределах `+-1.5 dB`. |
| **SL1-TC-04** | P1 | Unit | Проверить `Air = 0.0` (байпас), `Air = -1.0` (LPF срез ВЧ), `Air = +1.0` (буст ВЧ + ослабление 300 Hz). | Частотный отклик соответствует профилям, без резонансного выброса и клиппинга. |
| **SL1-TC-05** | P1 | Unit | Проверить `Noise` (`Tape` и `Vinyl`) на тишине и на пачке ударных. | В тишине шум затухает за `~300–500 мс`; каналы L/R декоррелированы; в `Tape` нет виниловых щелчков. |
| **SL1-TC-06** | P1 | CLI | Прогнать через `summertime-cli` 4 тестовых `.wav` (drums, rhodes, guitar, bass) на ключевых пресетных точках. | Файлы рендерятся без щелчков, явного алиасинга и перекоса громкости. |

---

## 5. GATE ПЕРЕХОДА К СЛАЙСУ 2

Переход к Слайсу 2 разрешен только при выполнении **всех** условий:

1. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` и `cargo test --workspace` полностью зеленые.
2. Пройдены все тест-кейсы `SL1-TC-01..06`, `DSP-01`, `DSP-02`.
3. Аудирование рендеров из `summertime-cli` подтвердило отсутствие слышимых щелчков, алиасинга и деградации атаки на Drum Bus.
4. Все изменения зафиксированы атомарными коммитами по [AGENTS.md](../../AGENTS.md).
