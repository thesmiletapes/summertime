# ADR-001: ПОДДЕРЖКА AUV2 ЧЕРЕЗ ОБЕРТКУ CLAP-WRAPPER

**Статус:** Исследование завершено (spike), выпуск отложен за пределы `v0.4.0`
**Дата:** 2026-12-03
**Связанный слайс:** Slice 3 (`v0.4.0` AUv2 wrapper spike)
**Целевой артефакт:** Universal `summertime.component` (`arm64` + `x86_64`) для Logic Pro и GarageBand

## 1. КОНТЕКСТ И ПОСТАНОВКА ЗАДАЧИ

Плагин `summertime` построен на фреймворке `nice-plug` (форк `nih-plug`), который экспортирует форматы **VST3** (`SummertimeLoFi01`) и **CLAP** (`com.summertime.audio.summertime`), но не имеет нативного бэкенда **Audio Unit v2 (AUv2)**. На macOS пользователи Logic Pro и GarageBand не могут загружать VST3 и CLAP напрямую без AU-обертки.

Цель исследования (spike): оценить техническую, лицензионную и эксплуатационную целесообразность сборки `summertime.component` поверх готового `summertime.clap` с помощью проекта [`free-audio/clap-wrapper`](https://github.com/free-audio/clap-wrapper) без усложнения основных крейтов `crates/` и релизного пайплайна `v0.4.0`.

## 2. АУДИТ ЛИЦЕНЗИЙ И СОВМЕСТИМОСТЬ С MIT

| Компонент | Версия / тег | Лицензия | Совместимость с `MIT` |
| --- | --- | --- | --- |
| `summertime` | `0.3.0` (цель `0.4.0`) | `MIT` | Базовая лицензия проекта |
| `free-audio/clap-wrapper` | `main` (`0.18.0`) | `MIT` | Полностью совместима |
| `free-audio/clap` (CLAP SDK) | `1.2.10` | `MIT` | Полностью совместима |
| `apple/AudioUnitSDK` | `AudioUnitSDK-1.1.0` | `Apache-2.0` | Совместима (`Apache-2.0` разрешена в `deny.toml`) |
| Системные фреймворки macOS (`AudioToolbox`, `AppKit`, `CoreFoundation`, `Foundation`, `CoreMIDI`) | macOS SDK | Системные API Apple | Совместима (динамическая линковка системных библиотек ОС) |

Вывод по лицензированию:

- **Юридических блокеров для `MIT` нет.** Код `clap-wrapper` и заголовки CLAP распространяются под `MIT`, а `apple/AudioUnitSDK` (подтягиваемый `clap-wrapper` через CMake CPM при `CLAP_WRAPPER_BUILD_AUV2=ON`) распространяется под `Apache License 2.0`.
- При включении `.component` в дистрибутив потребуется добавить уведомления о `clap-wrapper` (`MIT`) и `apple/AudioUnitSDK` (`Apache-2.0`) в `THIRD-PARTY-LICENSES.txt` и дистрибутивный пакет, а также проверить корректность `NOTICE` по требованиям `Apache-2.0`.

## 3. АРХИТЕКТУРА СБОРКИ И ОЦЕНКА ВЛИЯНИЯ НА ПРОЕКТ

### 3.1. СХЕМА ИНТЕГРАЦИИ CLAP-WRAPPER

В `clap-wrapper` предусмотрены два способа сборки AUv2:

1. Запуск CMake напрямую на корне `clap-wrapper` (`top_level_default.cmake`) не подходит для продакшена: он принудительно собирает дополнительный VST3-таргет (требующий `vst3sdk`) и жестко прописывает `INSTRUMENT_TYPE "aumu"`, `MANUFACTURER_CODE "clAd"`, `SUBTYPE_CODE "gWrp"`.
2. Целевой способ для эффекта `summertime` - минимальный внешний `CMakeLists.txt`, подключающий `clap-wrapper` через `add_subdirectory` и вызывающий `target_add_auv2_wrapper(...)` с явными параметрами:
   - `OUTPUT_NAME "summertime"`, `BUNDLE_IDENTIFIER "com.thesmiletapes.summertime"`;
   - `INSTRUMENT_TYPE "aufx"`, `MANUFACTURER_NAME "thesmiletapes"`, `MANUFACTURER_CODE "SmTp"`, `SUBTYPE_CODE "SmTm"`;
   - `MACOS_EMBEDDED_CLAP_LOCATION` указывает на готовый `target/universal-macos/summertime.clap`.

При такой схеме утилита `build-helper --fromclap` на этапе сборки читает метаданные из `summertime.clap` (имя, `CLAP_ID`, описание, features), генерирует `Info.plist` и точки входа `wrapAsAUV2_inst0Factory`, а `macos_include_clap_in_bundle` встраивает `summertime.clap` внутрь `summertime.component/Contents/PlugIns/summertime.clap`. Правки в Rust-крейтах `crates/` для прототипа не требуются.

### 3.2. ВЛИЯНИЕ НА СБОРКУ, РАЗМЕР И ПОДДЕРЖКУ

- **Время сборки в CI:** к текущей сборке `cargo xtask universal-macos` добавляются загрузка `free-audio/clap` + `apple/AudioUnitSDK` и компиляция ObjC++/C++ обертки под две архитектуры (`CMAKE_OSX_ARCHITECTURES="arm64;x86_64"`).
- **Размер артефактов:** итоговый `summertime.component` содержит внутри `Contents/PlugIns/summertime.clap` плюс скомпилированный Mach-O бинарь-адаптер AUv2. Для `summertime-X.Y.Z-macos-universal.pkg` это означает рост размера установщика ориентировочно на размер еще одного Universal-бандла с встроенным `.clap` (если не выносить общий `.clap` в `/Library/Audio/Plug-Ins/CLAP`, что усложняет автономность `.component`). Точные замеры размеров в КиБ и времени сборки в секундах вынесены в отчет CI-пайплайна `.github/workflows/auv2-spike.yml`.
- **Поддержка:** появляется зависимость на внешний C++/CMake стек (`clap-wrapper` + `AudioUnitSDK`) и отдельный контур регрессий Apple (`auval`, Logic Pro, GarageBand).

## 4. ТЕХНИЧЕСКИЕ ОГРАНИЧЕНИЯ И РИСКИ

### 4.1. МАППИНГ 26 ПАРАМЕТРОВ И ТЕКСТОВЫЕ ФОРМАТТЕРЫ

`SummertimeHostParams` экспортирует 26 параметров: 6 модулей по 4 параметра (`<mod>`, `<mod>_mode`, `<mod>_mix`, `<mod>_bypass`), `out_gain` и хостовый `bypass` (`.make_bypass()`).

Проверка исходного кода `clap-wrapper` (`src/detail/auv2/parameter.cpp`, `src/wrapasauv2.cpp`) показала:

- **Непрерывные параметры:** маппятся в `kAudioUnitParameterUnit_Generic` с флагом `kAudioUnitParameterFlag_IsHighResolution`, что предотвращает квантование к 100 шагам.
- **Перечисления и переключатели:** `CLAP_PARAM_IS_STEPPED` + `CLAP_PARAM_IS_ENUM` (6 параметров `*_mode`) переводятся в `kAudioUnitParameterUnit_Indexed`; булевы без enum (6 `*_bypass` и `bypass`) - в `kAudioUnitParameterUnit_Boolean`.
- **Форматтеры значений:** `value_to_text` прокидывается через `kAudioUnitProperty_ParameterStringFromValue`. При этом обратный ввод текста пользователем в стандартном окне параметров AUv2 (ParameterValueFromString) и корректность автоматизации всех 26 параметров требуют проверки в `auval` и Logic Pro.
- **Хостовый bypass:** параметр с `CLAP_PARAM_IS_BYPASS` связывается с `kAudioUnitProperty_BypassEffect` через `_bypassParamID`. Требуется проверка отсутствия рассинхрона между кнопкой байпаса слота в Logic Pro и внутренним `bypass` плагина при прогоне `auval`.

### 4.2. СОХРАНЕНИЕ PERSIST-СОСТОЯНИЯ (LOCK_OUT И UI_SCALE)

- `WrapAsAUV2::SaveState` и `RestoreState` опираются на расширение `CLAP_EXT_STATE` (`clap_plugin_state->save` / `load`) и сохраняют бинарный чанк `nice-plug` внутри `CFDictionary` (`kAUPresetDataKey`).
- Оба `#[persist]`-поля (`lock_out`, `ui_scale`) сериализуются `nice-plug` в том же state-потоке, что и параметры.
- **Риск:** при восстановлении проекта `SummertimePluginEditor::size()` считывает обновленный `ui_scale` до первого `resized`, но взаимодействие `RestoreState` с ранним открытием окна или повторным опросом размера в `WrapAsAUV2` на главном/фоновом потоке Logic Pro не проверялось на реальном хосте.

### 4.3. ОКНО EGUI / BASEVIEW, HIDPI И RFD В AUV2-ХОСТАХ

1. **Графика `baseview` (`NSOpenGLView` / `egui`):** `summertime` использует `nice-plug-egui 0.6.0` поверх `baseview 0.4.2` с `GlConfig` (OpenGL). `clap-wrapper` встраивает `NSView` (`CLAP_WINDOW_API_COCOA`), обслуживает `onIdle()` через `CFRunLoopTimer` (~10 мс) и применяет `[nsv setFrame:NSMakeRect(0, 0, w, h)]` при `gui_request_resize`. Известные риски на macOS: устаревание `NSOpenGLView` (deprecated), возможные артефакты композитинга в layer-backed view-иерархии и out-of-process XPC-хостинге (`AUHostingServiceXPC`) в Logic Pro / GarageBand, а также расхождение `backingScaleFactor` Retina-экранов с внутренним `ui_scale` (`100%..150%`).
2. **Высокорисковый узел - диалог сохранения пресетов `rfd 0.15`:** в `crates/summertime-plugin/src/user_presets.rs` функция `spawn_save_preset_dialog` вызывает `rfd::FileDialog::new()...save_file()` внутри `std::thread::spawn(...)`. На Windows это безопасно, но на macOS AppKit `NSSavePanel` обязан создаваться и выполняться на главном потоке приложения. Вызов `rfd` из фонового потока (и особенно внутри XPC-песочницы `AUHostingService` в Logic Pro / GarageBand) несет высокий риск deadlock, тихого отказа панели или падения. Дополнительно в XPC-песочнице требуется проверить запись и чтение каталога `~/Library/Application Support/thesmiletapes/summertime/presets` и работу `open_presets_folder`.
3. **Аудио-раскладки и Gatekeeper:** плагин объявляет три раскладки (`2 -> 2`, `1 -> 2`, `1 -> 1`). В Logic Pro раскладка `1 -> 2` (Mono-to-Stereo) и прохождение строгого сканирования `auval` требуют обязательного живого подтверждения. Кроме того, ad-hoc подпись (`codesign -s -`) без нотаризации Apple Developer ID ограничивает удобство установки `.component` на современных версиях macOS.

## 5. ИЗОЛИРОВАННЫЙ SPIKE-ПАЙПЛАЙН В CI

Для воспроизводимой проверки создан изолированный ручной workflow [`.github/workflows/auv2-spike.yml`](../.github/workflows/auv2-spike.yml), запускаемый строго через `workflow_dispatch`:

1. На раннере `macos-latest` собирает Universal `summertime.clap` командой `cargo xtask universal-macos`.
2. В изолированном временном каталоге (`RUNNER_TEMP`) клонирует `free-audio/clap-wrapper` (ветка/тег задается параметром `clap_wrapper_ref`, по умолчанию `main`), подтягивает зависимости (`clap` и `apple/AudioUnitSDK`) и собирает Universal `summertime.component` (`arm64;x86_64`, `aufx` / `SmTm` / `SmTp`) с вложенным `summertime.clap`.
3. Выполняет ad-hoc `codesign`, замеряет время сборки, размеры `.clap` и `.component`, проверяет архитектуры через `file` и `lipo -info`.
4. Устанавливает `.component` в `~/Library/Audio/Plug-Ins/Components/`, сбрасывает `AudioComponentRegistrar`, запускает `auval -a` и `auval -v aufx SmTm SmTp` (с сохранением вывода и кодов возврата) и выгружает артефакт `auv2-spike-report`.

**Статус исполнения в CI:** на момент утверждения данного ADR фактический live-запуск `auval` в CI еще не выполнялся, поскольку workflow `.github/workflows/auv2-spike.yml` вводится этим изменением и ожидает ручного триггера `workflow_dispatch` в GitHub Actions. Локальная среда разработки работает на Windows, где сборка `.component` и запуск `auval` недоступны.

## 6. ВЕРДИКТ (GO / NO-GO) И КРИТЕРИИ ВОЗВРАТА

**Решение для `v0.4.0`: NO-GO на включение формата AUv2 (`.component`) в релиз `v0.4.0`.**

Поставка AUv2 откладывается за пределы `v0.4.0` по следующим причинам:

- Релиз `v0.4.0` не должен блокироваться экспериментальной C++/CMake-оберткой и внешним SDK, которые еще не прошли live-валидацию `auval` и реальное тестирование в Logic Pro / GarageBand.
- В текущем коде `crates/summertime-plugin/src/user_presets.rs` выявлен явный macOS-риск с `rfd::FileDialog` в фоновом потоке (`std::thread::spawn`), а также не проверены OpenGL `baseview`, HiDPI `ui_scale` (`100%..150%`) и раскладка `1 -> 2` внутри XPC-контейнера `AUHostingService`.

### КРИТЕРИИ ВОЗВРАТА К ЗАДАЧЕ (ДЛЯ `V0.5.0+`)

Возврат к интеграции `summertime.component` в основной релизный пайплайн возможен только после выполнения всех условий:

1. Успешный ручной прогон `.github/workflows/auv2-spike.yml` (`workflow_dispatch`): стабильная сборка Universal `.component` без ручных правок SDK, приемлемое время CI и размер бандла, а также прохождение `auval -v aufx SmTm SmTp` без критических ошибок (`PASSED`).
2. Исправление macOS-ветки диалога сохранения пресетов (`rfd`) в `user_presets.rs` для безопасного исполнения на главном потоке без блокировки AU-хоста.
3. Прохождение ручного Gate на стенде macOS в **Logic Pro** и **GarageBand**: работа `2 -> 2` / `1 -> 2` / `1 -> 1`, автоматизация всех 26 параметров, корректный Hint/значения и байпас, сохранение и восстановление `lock_out` и `ui_scale`, переключение масштаба `100%..150%` и сохранение пользовательских пресетов.
4. Определение политики подписи и нотаризации Apple Developer ID для `.component` и обновление `THIRD-PARTY-LICENSES.txt` с учетом `clap-wrapper` (`MIT`) и `AudioUnitSDK` (`Apache-2.0`).
