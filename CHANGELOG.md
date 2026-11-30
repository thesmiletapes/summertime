# CHANGELOG

Все заметные изменения проекта `summertime` фиксируются в этом файле.
Формат основан на Keep a Changelog и схеме версионирования SemVer.

## [0.2.0] - UNRELEASED

### ДОБАВЛЕНО

- Крейт `crates/summertime-wasm` (`wasm32-unknown-unknown`, `cdylib` + `rlib`, без внешних зависимостей) с 4 независимыми инстансами `SummertimeDsp`, фиксированными скретч-буферами и C ABI для `AudioWorkletGlobalScope`.
- Интерактивная 4-дорожечная мини-DAW в `site/` на базе `AudioWorklet` + WASM DSP (`drums`, `rhodes`, `guitar`, `bass`), загрузка пользовательских `.wav`/`.mp3`, поканальные `mute` / `solo` и глобальный `bypass`.
- Доступные поповеры `?` с ограничением по границам вьюпорта на лендинге `site/` и переключение байпаса модулей в интерактивном макете.
- Линтеры фронтенда (`html-validate`, `stylelint`, `eslint`) и единый скрипт `npm run lint`.
- CI-пайплайн `.github/workflows/ci.yml`: проверки Rust (`fmt`, `clippy`, `test`), сборка `summertime-wasm`, `markdownlint-cli2` и `npm run lint` на Ubuntu, а также бандлинг `xtask` и прогон `clap-validator` и Steinberg VST3 `validator` на Windows.
- Файл `CHANGELOG.md`.

### ИЗМЕНЕНО

- Оптимизация `site/app.js` и `site/styles.css`: dirty-checking в `requestAnimationFrame` и пауза `<canvas>`-цикла в простое.
- Обновлен `.github/workflows/pages.yml`: сборка `summertime-wasm` в `site/assets/wasm/summertime.wasm` перед публикацией GitHub Pages.
- Обновлен `AGENTS.md`: пострелизный процесс (SemVer, ветки, обратная совместимость параметров/пресетов/состояния), новые области коммитов (`site`, `wasm`, `installer`, `packaging`, `ci`), обязательные проверки и чеклист релиза.
- Обновлен `README.md` под возможности `v0.2.0` и веб-демо мини-DAW.
- Проведен аудит `Cargo.lock`: обновлен `THIRD-PARTY-LICENSES.txt` (372 сторонних крейта, добавлен текст `Unicode-3.0`, подтверждена полная совместимость с лицензией `MIT`).

## [0.1.1] - 2026-11-30

### ДОБАВЛЕНО

- Аудио-раскладки `1 -> 1` (True Mono) и `1 -> 2` (Mono-to-Stereo) в дополнение к `2 -> 2` (Stereo), а также флаг `ClapFeature::Mono`.
- 6 параметров мягкого байпаса модулей (`warmth_bypass`, `dust_bypass`, `air_bypass`, `wobble_bypass`, `noise_bypass`, `bloom_bypass`) с переключением без щелчков по клику на название модуля.
- Пользовательские `.json` пресеты (`schema_version: 1`): сохранение через системный диалог (`rfd`), загрузка, удаление с подтверждением и открытие папки пресетов.
- Переключатель `lock out` (сохраняет уровень `out` при смене пресетов, `#[persist = "lock_out"]`).
- Фиксированное масштабирование интерфейса в 4 шага (`100%`, `115%`, `130%`, `150%`) с сохранением `#[persist = "ui_scale"]`.
- Встроенный стек Undo/Redo в редакторе плагина (`Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y`, до 64 шагов).
- Статический лендинг плагина в каталоге `site/` и `.github/workflows/pages.yml` для публикации на GitHub Pages.

### ИСПРАВЛЕНО

- Устранены зависания перерисовки Win32 (`ValidateRect` после `WM_PAINT`), обрезка интерфейса при увеличении масштаба и падения DAW при переключении размера окна (переход на `set_zoom_factor` и учет `ui_scale` в `Editor::size()`).
- Заблокировано управление ручками забайпашенных модулей, добавлено усечение длинных имен пресетов и выравнивание всплывающих подсказок.

## [0.1.0] - 2026-11-30

### ДОБАВЛЕНО

- Pure-Rust DSP-ядро `summertime-dsp` из 6 модулей (`warmth -> dust -> air -> wobble -> noise -> bloom -> out`) с нулевыми аллокациями в `process()`, защитой от денормалов (FTZ/DAZ) и выравниванием задержки (`Dry Delay`).
- Плагин `summertime` на базе `nice-plug` и `nice-plug-egui` (форматы VST3 и CLAP для Windows 11 x64, 20 параметров хоста, ~5 мс PDC, форматтеры Hint Bar для FL Studio 2026).
- Кастомный интерфейс `680x360` с 6+6 процедурными анимациями модулей, умным repaint и поддержкой HiDPI.
- 10 встроенных пресетов в 5 категориях (`init`, `drum bus`, `melodic`, `bass`, `master`) и атомарный откат пресетов в DAW.
- CLI-утилита `summertime-cli` для оффлайн-рендера и тестирования на `.wav` файлах.
- Лицензия `MIT`, аудит зависимостей в `THIRD-PARTY-LICENSES.txt` и валидация `clap-validator` и Steinberg VST3 `validator`.
