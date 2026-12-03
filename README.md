<!-- markdownlint-disable MD041 -->
<div align="center">
  <img src="docs/public/banner.png" alt="summertime" width="760" />

# SUMMERTIME

Минималистичный lo-fi и цвето-обрабатывающий аудиоплагин для **Windows 11 (x64)**, **macOS (Universal)** и **Linux (x64)** в форматах **VST3** и **CLAP**, а также интерактивная 4-дорожечная мини-DAW в браузере на базе **WASM + AudioWorklet**.

  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-stable-C97B53?style=flat-square&labelColor=4A4642" alt="Rust" /></a>
  <img src="https://img.shields.io/badge/format-VST3-B8864D?style=flat-square&labelColor=4A4642" alt="VST3" />
  <img src="https://img.shields.io/badge/format-CLAP-B8864D?style=flat-square&labelColor=4A4642" alt="CLAP" />
  <img src="https://img.shields.io/badge/web-WASM%20AudioWorklet-B8864D?style=flat-square&labelColor=4A4642" alt="WASM AudioWorklet" />
  <img src="https://img.shields.io/badge/framework-nice--plug-8C7A6B?style=flat-square&labelColor=4A4642" alt="nice-plug" />
  <img src="https://img.shields.io/badge/GUI-egui-8C7A6B?style=flat-square&labelColor=4A4642" alt="egui" />
  <img src="https://img.shields.io/badge/OS-Windows%2011%20%7C%20macOS%20%7C%20Linux-6E6A64?style=flat-square&labelColor=4A4642" alt="Windows 11 | macOS | Linux" />
  <a href="https://github.com/thesmiletapes/summertime/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-3B9E87?style=flat-square&labelColor=4A4642" alt="MIT License" /></a>
</div>

<!-- markdownlint-enable MD041 -->

**`summertime`** - 6-модульный процессор характера и пространства для ударных, клавишных, гитары, баса и полировки микса. Построен на собственном real-time DSP-ядре на Rust (`summertime-dsp`) с нулевыми аллокациями в аудиопотоке, защитой от денормалов (FTZ/DAZ), выравниванием задержки (PDC), поддержкой моно и стерео раскладок (`2 -> 2`, `1 -> 2`, `1 -> 1`) и масштабируемым интерфейсом на `nice-plug-egui`.

## ВЕБ-ДЕМО (4-ДОРОЖЕЧНАЯ МИНИ-DAW)

Попробовать звучание `summertime` можно прямо в браузере на странице проекта в каталоге [site/](site/index.html) (GitHub Pages: `https://thesmiletapes.github.io/summertime/`):

- То же самое Rust DSP-ядро `summertime-dsp`, скомпилированное в `summertime-wasm` (`wasm32-unknown-unknown`, zero-alloc, без внешних JS-зависимостей) внутри `AudioWorklet`.
- 4 независимые дорожки (`drums`, `rhodes`, `guitar`, `bass`) с собственными состояниями модулей, пресетами, `mute`, `solo` и глобальным `bypass`.
- Поддержка загрузки пользовательских `.wav` и `.mp3` файлов через перетаскивание или выбор файла.

## АРХИТЕКТУРА ЦЕПОЧКИ

Обработка поддерживается в конфигурациях `2 -> 2` (Stereo), `1 -> 2` (Mono-to-Stereo) и `1 -> 1` (True Mono) по фиксированной студийной цепочке модулей:

<div align="center">
  <img src="docs/public/pipeline.png" alt="Схема цепочки модулей summertime" width="720" />
</div>

- Каждый из 6 модулей имеет макро-ручку (`0% .. 100%`), переключатель характера `mode`, индивидуальный регулятор `mix` (`0% .. 100%`) и собственный мягкий байпас (клик по названию модуля, 26 параметров хоста).
- При нулевой интенсивности (`<= 0.1%`), `mix = 0%` или включенном байпасе модуля обработка обходится без щелчков.
- В модуле `wobble` регулятор `mix` масштабирует глубину модуляции без смешивания с сухим сигналом, что исключает фазовый гребенчатый фильтр.
- Секция мастера включает выходной трим `out` (`-18.0 .. +12.0 dB`) с мягким защитным лимитером, переключатель `lock out` (сохраняет уровень `out` при смене пресетов) и бесшовный хостовый `bypass` (кроссфейд 25 мс).

## МОДУЛИ И РЕЖИМЫ

| Модуль | Назначение | Режимы (`mode`) |
| --- | --- | --- |
| `warmth` | 2x оверсэмплинг сатурации, красящий EQ, аналоговая компрессия и авто-гейн | `tape`, `tube`, `crunch` |
| `dust` | Винтажный сэмплер-кранч, mu-law/SRR текстура и красящий фильтр | `mpc`, `vinyl`, `lofi` |
| `air` | Динамический ВЧ-эксайтер или теплый резонансный LPF | `fresh`, `silk`, `muff` |
| `wobble` | Органический wow & flutter на дробной линии задержки (~5 мс PDC) | `wow`, `tape`, `warped` |
| `noise` | Процедурный стерео-шум с динамической подклейкой к входному сигналу | `tape`, `vinyl`, `pink`, `muff` |
| `bloom` | Стерео FDN-реверберация, диффузия задержки и октавный шиммер | `room`, `hall`, `smile`, `shimmer` |

## ИНТЕРФЕЙС И УПРАВЛЕНИЕ

Базовое окно `680x360` с процедурными анимациями модулей, индикацией уровня, масштабированием в 4 шага (`100%`, `115%`, `130%`, `150%`) и сохранением выбранного масштаба в состоянии проекта DAW:

- **Управление параметрами:** `drag`, `shift`/`ctrl` для точной подстройки, `double-click` для сброса, колесико мыши и клик по точкам `mode`.
- **Байпас модулей:** клик по названию любого модуля мягко отключает или включает его без щелчков.
- **Undo / Redo:** `Ctrl+Z` для отмены и `Ctrl+Shift+Z` / `Ctrl+Y` для повтора жестов внутри редактора (до 64 шагов), плюс атомарный откат пресетов в DAW.
- **Проверка обновлений:** клик по названию `summertime` в шапке открывает подтверждение ручной проверки новой версии (без фоновых запросов в сеть), скачивает инсталлятор ОС с проверкой `SHA256` и запускает мастер установки (на Linux открывает страницу релиза).

<div align="center">
  <img src="docs/public/demo_lifecycle.gif" alt="Демонстрация интерфейса summertime и процедурных анимаций модулей" width="680" />
</div>

## ПРЕСЕТЫ (ВСТРОЕННЫЕ И ПОЛЬЗОВАТЕЛЬСКИЕ)

Плагин содержит 10 встроенных пресетов, сгруппированных по 5 категориям, с пружинной анимацией ручек и сглаженным переключением звука без щелчков:

| Категория | Пресеты |
| --- | --- |
| `init` | `default (clean)` |
| `drum bus` | `dusty break`, `golden punch` |
| `melodic` | `rhodes breeze`, `sunlit guitar`, `old cassette`, `vinyl rhodes` |
| `bass` | `warm sub glue` |
| `master` | `summer glue`, `air & shine` |

Дополнительно поддерживаются пользовательские `.json` пресеты:

- Сохранение текущего состояния через системный диалог (`save`), удаление с подтверждением и быстрое открытие папки пресетов (`%APPDATA%\thesmiletapes\summertime\presets` на Windows).
- Переключатель `lock out` фиксирует значение выходного уровня `out` при переключении встроенных и пользовательских пресетов.

<div align="center">
  <img src="docs/public/demo_presets.gif" alt="Переключение встроенных пресетов summertime" width="680" />
</div>

## УСТАНОВКА (WINDOWS 11 X64)

Плагин поддерживает раскладки `2 -> 2` (Stereo), `1 -> 2` (Mono-to-Stereo) и `1 -> 1` (True Mono):

- **Пакетный менеджер (`winget`):** `winget install thesmiletapes.summertime` (манифесты: `packaging/windows/winget/`).
- **Инсталлятор (`.exe`):** запустите `summertime-*-windows-x64-setup.exe` и выберите компоненты (`VST3` и/или `CLAP`). Мастер ставит бандлы в `C:\Program Files\Common Files\VST3` и `C:\Program Files\Common Files\CLAP`, перед записью проверяет запущенные DAW и создает папку пресетов `%APPDATA%\thesmiletapes\summertime\presets\` без удаления пресетов при деинсталляции. Сценарий Inno Setup: `packaging/windows/summertime.iss`.
- **Ручная установка из `.zip`:** скопируйте `summertime.vst3` в `C:\Program Files\Common Files\VST3` и `summertime.clap` в `C:\Program Files\Common Files\CLAP`.

После установки выполните повторное сканирование плагинов в вашей DAW.

## УСТАНОВКА (MACOS UNIVERSAL)

Universal-бандлы (`arm64` + `x86_64`) имеют ad-hoc подпись (`codesign -s -`):

- **Homebrew Cask:** `brew install --cask thesmiletapes/tap/summertime` (формула: `packaging/macos/Casks/summertime.rb`).
- **Инсталлятор (`.pkg`):** запустите `summertime-*-macos-universal.pkg` и выберите форматы (`VST3` в `/Library/Audio/Plug-Ins/VST3/`, `CLAP` в `/Library/Audio/Plug-Ins/CLAP/`). Скрипт сборки: `packaging/macos/build_pkg.sh`.
- **Ручная установка из `.zip`:** скопируйте `summertime.vst3` в `~/Library/Audio/Plug-Ins/VST3/` и `summertime.clap` в `~/Library/Audio/Plug-Ins/CLAP/`, затем снимите карантин в терминале:

    ```bash
    xattr -cr ~/Library/Audio/Plug-Ins/VST3/summertime.vst3
    xattr -cr ~/Library/Audio/Plug-Ins/CLAP/summertime.clap
    ```

После установки выполните повторное сканирование плагинов в вашей DAW.

## УСТАНОВКА (LINUX X64)

Поддерживается системная установка (`/usr/lib/vst3/`, `/usr/lib/clap/`) и пользовательская (`~/.vst3/`, `~/.clap/`) через пакеты и скрипты из `packaging/linux/`:

- **Arch Linux / CachyOS:** бинарный пакет из релиза (`curl -fsSLO https://github.com/thesmiletapes/summertime/releases/latest/download/PKGBUILD-bin && makepkg -p PKGBUILD-bin -si`, шаблон в `packaging/linux/aur-bin/PKGBUILD`; публикация в AUR отложена из-за закрытия регистрации) или сборка из исходников через `packaging/linux/PKGBUILD` (`makepkg -si`).
- **Ubuntu / Debian:** сборка `.deb` через `packaging/linux/build-deb.sh` и установка через `sudo dpkg -i summertime_*_amd64.deb`.
- **Универсальный архив (`.tar.zst` / `.tar.gz`):** сборка через `packaging/linux/build-tar.sh`; после распаковки запустите `./install.sh` (ставит в `~/.vst3/` и `~/.clap/` без `sudo`) или `./install.sh --uninstall` для удаления.

После установки выполните повторное сканирование плагинов в вашей DAW.

## СОВЕТЫ ПО DAW И УСТРАНЕНИЕ НЕПОЛАДОК

- **FL Studio 2026:**
  - Если при открытом окне плагина падает FPS или наблюдаются проблемы с масштабированием, откройте настройки обертки плагина (Wrapper Settings) и отключите опцию `DPI aware`.
  - Режим `Bridged` используйте только как крайнюю диагностическую меру.
  - Хостовый `bypass` управляется через кнопку слота микшера FL Studio (в UI отдельная кнопка отсутствует); смена пресетов поддерживает атомарный откат через `Ctrl+Z`.
- **Ableton Live (Windows):**
  - На HiDPI-мониторах при необходимости включите *Auto-Scale Plugin Window* в контекстном меню плагина.
- **Logic Pro и GarageBand (macOS):**
  - Релиз поставляется в форматах `VST3` и `CLAP`; формат Audio Unit (`AUv2`, `.component`) в сборку не включен (решение и критерии возврата зафиксированы в [ADR-001-AUV2-WRAPPER.md](docs/ADR-001-AUV2-WRAPPER.md)).

## АВТОРЫ И УЧАСТНИКИ

- [thesmiletapes](https://github.com/thesmiletapes) - автор и разработка
<!-- - [bukabtw](https://github.com/bukabtw) - QA и тестирование в Ableton Live -->

## ПОДДЕРЖАТЬ ПРОЕКТ

`summertime` распространяется бесплатно с открытым исходным кодом под лицензией MIT. Если плагин помогает в работе над музыкой, добровольная поддержка поможет развивать DSP, кросс-платформенные сборки, тестирование в DAW и сертификаты подписи для macOS и Windows:

- **Boosty:** [boosty.to/thesmiletapes](https://boosty.to/thesmiletapes)
- **Telegram:** [@bedin_catalogue](https://t.me/bedin_catalogue)
- **USDT (сеть TRON TRC-20):**

```text
TEmNeFxgz6QwSXFtHWwjvGsgjK5vSTVyWW
```

## ЛИЦЕНЗИЯ

Проект распространяется под лицензией [MIT](https://github.com/thesmiletapes/summertime/blob/main/LICENSE).

Сведения о сторонних крейтах Rust и встроенных шрифтах (`Space Grotesk`, `JetBrains Mono` под лицензией SIL OFL 1.1) приведены в [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
