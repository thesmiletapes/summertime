# СЛАЙС 5 (E4): ВАЛИДАЦИЯ СТАНДАРТОВ, ЛИЦЕНЗИЯ И РЕЛИЗ

**Цель:** доказать соответствие бандлов `.vst3` и `.clap` спецификациям форматов через официальные валидаторы, финализировать лицензию и документацию пользователя и выпустить проверенный release `.zip`.

## 1. ГРАНИЦЫ СЛАЙСА

**Входит:**

- Финализация метаданных плагина (`VENDOR = "thesmiletapes"`, `URL = "https://github.com/thesmiletapes/summertime"`, `CLAP_MANUAL_URL` / `CLAP_SUPPORT_URL` на README и Issues репозитория) до публикации `v0.1.0`.
- Установка и прогон `clap-validator` (`VAL-01`) и VST3 `validator` (`VAL-02`).
- Аудит лицензий всех зависимостей в `Cargo.lock` и создание корневого файла `LICENSE` (**MIT**, т.к. все зависимости совместимы с MIT) + `THIRD-PARTY-LICENSES.txt`.
- Создание `README.md` (описание плагина, 6 модулей и их режимов, пути установки `.vst3`/`.clap` в Windows 11, советы для FL Studio 2026: отключение `DPI aware` при просадке FPS и режим `Bridged` как крайний diagnostic fallback, а также совет по *Auto-Scale Plugin Window* для Ableton Live на HiDPI).
- Финальная чистая проверка release-бандлов в FL Studio 2026 (сохранение/загрузка проекта `.flp` и `.fst` пресетов) + P1 smoke-проверка VST3 в Ableton Live (на ПК друга: скан, кнопка `[O]` bypass, Auto-Scale DPI, Freeze/Tail, сохранение проекта).
- Сборка финального `.zip`-архива в локальную папку `dist/` (не коммитится в git).

**Не входит:** инсталлятор Inno Setup, подпись кода (code signing), macOS/Linux сборки, моно-дорожки (`1 -> 1` / `1 -> 2`) и перерисовка Header плагина под графический логотип (логотип/баннер в `.png` используется только для GitHub и `README.md`).

## 2. ИНЖЕНЕРНЫЕ ТРЕБОВАНИЯ И РЕШЕНИЯ

1. **Валидация CLAP (VAL-01):** `clap-validator` устанавливается из `free-audio/clap-validator` (`cargo install --git https://github.com/free-audio/clap-validator` или бинарный релиз) и запускается на release-бандле `.clap`.
2. **Валидация VST3 (VAL-02):** используется официальный `validator` из Steinberg VST3 SDK; запуск `validator -e <plugin>.vst3` обязателен до сборки `.zip`.
3. **Юридическая чистота (R-06):**
   - VST 3.8 SDK с октября 2025 распространяется под **MIT**, а предварительный аудит `Cargo.lock` подтвердил отсутствие copyleft-only зависимостей (`nice-plug` - `ISC`, `vst3` - `MIT OR Apache-2.0`, `clap-sys` - `MIT/Apache-2.0`, `egui` - `MIT OR Apache-2.0`, `r-efi` и `self_cell` с permissive OR-лицензиями, шрифты под `SIL OFL 1.1`).
   - В Слайсе 5 выполняется финальная проверка актуального `Cargo.lock`, фиксируется корневой `LICENSE` (**MIT**) и обновляется `THIRD-PARTY-LICENSES.txt` (включая уведомления `OFL-FONTS.txt`).
4. **Метаданные и совместимость проектов:** перед первым публичным тегом `v0.1.0` фиксируются `VENDOR`, `URL`, `CLAP_MANUAL_URL`, `CLAP_SUPPORT_URL` в `crates/summertime-plugin/src/lib.rs`, при этом `VST3_CLASS_ID` и `CLAP_ID` не меняются после релиза ради обратной совместимости `.flp`/`.fst`.
5. **Чистая проверка состояния:** плагин обязан корректно сохранять и восстанавливать все 20 параметров (включая все `*_mode`, `*_mix`, `out` и хостовый `bypass`) при сохранении и повторном открытии проекта FL Studio.

## 3. ЗАДАЧИ РЕАЛИЗАЦИИ

1. Обновить метаданные плагина в `crates/summertime-plugin/src/lib.rs` (`VENDOR`, `URL`, `CLAP_MANUAL_URL`, `CLAP_SUPPORT_URL`).
2. Установить/собрать `clap-validator` и VST3 `validator`, прогнать `VAL-01` и `VAL-02` и исправить любые обнаруженные нарушения протоколов.
3. Провести финальный аудит лицензий `Cargo.lock`, добавить `LICENSE` (MIT) и `THIRD-PARTY-LICENSES.txt`.
4. Написать `README.md` (лаконично, с логотипом/баннером, инструкцией установки на Windows 11 и разделом устранения неполадок FL Studio).
5. Выполнить чистую установку release `.vst3` и `.clap`, проверить сохранение/загрузку `.flp` и `.fst` в FL Studio 2026.
6. Собрать финальный `.zip` в `dist/` с бандлами, `README.md`, `LICENSE` и `THIRD-PARTY-LICENSES.txt`.

## 4. ТЕСТ-КЕЙСЫ

| ID | Приоритет | Среда | Проверка и шаги | Ожидаемый результат |
| --- | --- | --- | --- | --- |
| **VAL-01** | P0 | CLI | `clap-validator validate target/bundled/summertime.clap` | Все тесты пройдены: `0 failed`, `0 warnings`. |
| **VAL-02** | P0 | CLI | `validator -e target/bundled/summertime.vst3` | Все тесты пройдены: `0 tests failed`. |
| **SL5-TC-01** | P0 | CLI / Docs | Проверить лицензии `Cargo.lock` и соответствие `LICENSE` и `README.md`; прогнать `markdownlint-cli2`. | Отсутствуют конфликты лицензий; `README.md` и все `.md` проходят `markdownlint-cli2` с `0` ошибок. |
| **SL5-TC-02** | P0 | FL Studio 2026 | Распаковать `.zip` из `dist/`, скопировать в `C:\Program Files\Common Files\VST3` и `CLAP`, просканировать в FL Studio, настроить параметры, сохранить `.flp` и `.fst`, перезапустить FL Studio и открыть проект. | Оба формата обнаруживаются и загружаются без ошибок; состояние всех 20 параметров восстанавливается 1-в-1. |
| **SL5-TC-03** | P1 | Ableton Live (Windows) | Smoke-проверка `.vst3` на ПК с Ableton Live: скан плагина, открытие/перетаскивание UI на HiDPI (*Auto-Scale Plugin Window*), переключение кнопки `[O]` (Device Activator / `kIsBypass`), Freeze/Export с `bloom`, сохранение и повторное открытие `.als`. | Плагин стабильно сканируется, кнопка `[O]` работает без щелчков, хвост `bloom` не обрезается при Freeze/Export, все параметры восстанавливаются. |
| **SL5-TC-04** | P0 | Авто | Финальный прогон `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. | Полностью зеленый статус после всех правок. |

## 5. GATE ПРИЕМКИ РЕЛИЗА

Продукт считается готовым к публикации только при выполнении **всех** условий:

1. `VAL-01` (`0 failed`, `0 warnings`) и `VAL-02` (`0 tests failed`) пройдены на финальном release-коммите.
2. `SL5-TC-01`, `SL5-TC-02`, `SL5-TC-04` пройдены, `LICENSE` согласована с `Cargo.lock` (`SL5-TC-03` рекомендуется как P1 smoke-проверка в Ableton Live).
3. Финальный `.zip` проверен чистой установкой в FL Studio 2026.
4. Репозиторий чист (`git status` без мусора), история коммитов оформлена по [AGENTS.md](../../AGENTS.md).
