# Сборка, архитектура, ограничения и проверки

Смотрите также [README](../README.md), [оглавление документации](README.md) и [реестр переноса](PORT.md).

## Сборки на GitHub

**Discord.** В клиент встроен публичный Application ID Rivive `1587384492136333465`. Для собственной сборки можно задать `RIVIVE_DISCORD_APP_ID` при сборке или запуске. Значение при запуске имеет приоритет. Пустые значения пропускаются. Секрет приложения и токен бота не нужны.

**Новости Rivive.** Обновляйте `assets/news/ru.txt` и `assets/news/en.txt` вместе с изменениями клиента. Строки вида `|Заголовок|` выводятся крупным шрифтом. При изменении текста новая сборка автоматически отмечает новости как непрочитанные.

**Выпуск версии.** Публичный тег отмечает состояние открытого кода. Готовые архивы в [Releases](https://github.com/kineltim/Rivive/releases) собираются отдельно с дополнительными закрытыми компонентами. Сверяйте архивы с `SHA256SUMS.txt` из того же выпуска.

**Проверка архива.** Скачайте `SHA256SUMS.txt` из того же выпуска. В Linux выполните `sha256sum rivive-linux-x64.tar.gz`, в PowerShell `Get-FileHash .\rivive-windows-x64.zip -Algorithm SHA256`. Сравните результат со строкой своего архива.

## Сборка из исходников

Сборка проверена на Linux с Rust 1.98.1. Для графической версии нужны следующие компоненты:

- Cargo и системный компоновщик.
- Утилита `pkg-config`.
- Файлы разработки ALSA, `libudev` и `libdbus-1`.
- Загрузчик Vulkan и совместимый драйвер либо OpenGL с EGL во время запуска в Linux.

Текстуры, шрифт, тема меню и звуки встраиваются в исполняемый файл. Каталог оригинального клиента DDNet для запуска не требуется.

### Обычная сборка

```sh
cargo build --release --locked
install -m755 target/release/rivive ./rivive
```

### Разовая сборка во временный каталог `target`

Чтобы не накапливать артефакты сборки в каталоге проекта, соберите бинарный файл во временный каталог. Следующая сборка в новом каталоге заново скомпилирует зависимости:

```sh
(
  set -eu
  build_dir=$(mktemp -d)
  export CARGO_TARGET_DIR="$build_dir/target" CARGO_INCREMENTAL=0
  trap 'cargo clean --target-dir "$CARGO_TARGET_DIR" && rmdir "$build_dir"' EXIT
  cargo build --release --locked
  install -m755 "$CARGO_TARGET_DIR/release/rivive" ./rivive.new
  mv -f ./rivive.new ./rivive
)
```

### Сборка без графики и звука

Сборка с флагом `--no-default-features` отключает графику и звук. Обе сборки поддерживают режимы `--headless` и `--frames N`:

```sh
cargo run --locked --no-default-features -- 127.0.0.1:8303 --frames 30
```

## Реализованные модули

| Модули в `src/` | Возможности |
| --- | --- |
| `codec.rs`, `huffman.rs`, `transport.rs` | Упаковка чисел и строк, сжатие Хаффмана, UDP, TKEN, подтверждения и повторная отправка |
| `seven/`, `wardrobe.rs`, `desktop/skin/seven.rs`, `desktop/draw/tee7.rs` | Протокол 0.7, составные скины 0.7, личные наборы JSON, редактор, предпросмотр и отрисовка |
| `client.rs`, `server_info.rs`, `download.rs` | Вход на сервер, смена карты, загрузка, ввод, чат, голосования, эмоции и зрители |
| `demo.rs`, `snapshot/demo.rs`, `client/demos.rs` | Запись, индекс кадров, дельты, воспроизведение, перемотка и монтаж демо |
| `ghost.rs`, `client/ghosts.rs`, `desktop/ghosts.rs` | Формат TWGHOST, автоматическая и ручная запись, показ призрака |
| `map/document.rs`, `desktop/editor.rs`, `desktop/local.rs` | Изменение карт и запуск локальной проверки |
| `snapshot.rs` | Сборка частей, контрольная сумма, дельты, история снимков и поиск расширенных объектов по UUID |
| `map.rs`, `desktop/scene.rs` | DATA версии 3 и 4, игровые слои, тайлы, текстуры, четырёхугольники, параллакс, обрезка групп и анимация |
| `physics.rs`, `physics/` | Расчёт движения, прыжков, столкновений, полёта и тяги крюка, тайлов и траекторий снарядов |
| `desktop/` | Окно `winit`, захват мыши, рендер через `wgpu` (Vulkan, OpenGL, DirectX 12, Metal), браузер серверов, консоль, привязки, настройки, скины, оружие, эффекты, индикаторы, таблица игроков и микшер звуков |

## Текущие ограничения

- **Предсказание.** [Окно прогноза](../src/physics/prediction_options.rs#L64) допускает до 49 тиков без поддержки дополнительного запаса сервером и до 64 при поддержке и запасе 300 мс. Поддерживаются `Sv_PreInput`, команды, соло, крюк по игрокам, заморозка, стопперы, ускорители, дополнительные прыжки, часть телепортов, зоны `tune` и `tune_zone`, состояния переключателей, двери `DDNetLaser`, пули, гранаты, молоток и дробовик с отскоками. При нескольких выходах телепорта выбор остаётся за сервером. Взаимодействия нескольких игроков и порядок срабатывания тайлов могут отличаться от оригинала. В режимах `cl_antiping_players 2` и `3` контакты отслеживаются только в текущем окне предсказания. Возможны поправки сервера при телепортации снарядов, сериях рикошетов, новых выстрелах турелей и неизвестном вводе других игроков. Урон и подбор предметов подтверждает сервер.
- **Графика и шрифты.** Отрисовка персонажей и эффекты упрощены, а отдельное поле скоростей `CFlow` не перенесено. При ошибке чтения оформления доступен режим игровых тайлов. Без резервного шрифта часть иероглифов заменяется пустыми квадратами.
- **Редактор и локализация.** Квады, огибающие и источники звука редактируются мышью. Набор инструментов и расположение элементов отличаются от DDNet. Доступны 39 языков. Часть сообщений об ошибках остаётся на английском языке.
- **Прочее.** В работе остаются полная поддержка протокола 0.7, полный монтаж демо, автообновление, приглашения через Discord и проверка других платформ. Подробный список открытых задач приведён в [REMAINING.md](REMAINING.md).

## Проверки и тестирование

Для базовой проверки из чистой копии репозитория выполните:

```sh
cargo test --release --locked
```

Тестовые данные, включающие карту `Tutorial.map` для 0.7 и подмножество шрифта для проверки растеризации, описаны в [tests/fixtures/README.md](../tests/fixtures/README.md).

### Проверка форматирования, линтеров, реестров и модульных тестов

Для проверки реестров и эталонов требуются соседнее дерево DDNet по пути `../ddnet` и компилятор `g++` с поддержкой C++17 для браузера и C++20 для скинов:

```sh
cargo fmt --check
python3 tests/client_inventory.py --check
python3 tests/menu_inventory.py --check
python3 tests/protocol_inventory.py --check
python3 tests/world_inventory.py --check
python3 tests/browser_reference.py --check
python3 tests/skins_reference.py --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --no-default-features
```

Чтобы сверить имена команд консоли и настроек с деревом DDNet, выполните следующую команду. Добавьте `RIVIVE_UPDATE_INTERFACES=1`, чтобы обновить [INTERFACES.md](INTERFACES.md):

```sh
cargo test --locked --release --bin rivive original_console_inventory -- --ignored
```

Команда `cargo test --locked --bin rivive original_profile_inventory -- --ignored` проверяет перенос сохраняемых параметров из `config_variables.h` и стандартной раскладки из `binds.cpp` закреплённой версии DDNet. Нужен `cpp`.

### Сквозные тесты с локальным `DDNet-Server`

Соберите `DDNet-Server` и утилиту `demo_extract_chat` из соседнего дерева `../ddnet`. Для тестов 0.7 сервер должен видеть каталог `data/maps7`:

```sh
cmake -S ../ddnet -B /tmp/rivive-server -G Ninja -DCLIENT=OFF -DTOOLS=OFF -DDOWNLOAD_GTEST=OFF -DCMAKE_BUILD_TYPE=Debug
cmake --build /tmp/rivive-server --target DDNet-Server -j 8

cmake -S ../ddnet -B /tmp/rv-demo-tools -G Ninja -DCLIENT=OFF -DSERVER=OFF -DTOOLS=ON -DDOWNLOAD_GTEST=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build /tmp/rv-demo-tools --target demo_extract_chat -j 5
```

Запуск сетевых, протокольных и демо-тестов:

```sh
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --test server -- --ignored --nocapture
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --release --test sixup -- --ignored --nocapture
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --release --bin rivive desktop::dummy -- --include-ignored --nocapture
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --bin rivive console_on_original_server -- --ignored --nocapture
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --bin rivive imported_controls_on_original_server -- --ignored
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --release --bin rivive desktop::network -- --include-ignored --test-threads=1
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --release --test live_demo -- --ignored
DDNET_SERVER=/tmp/rivive-server/DDNet-Server DDNET_DEMO_EXTRACT_CHAT=/tmp/rv-demo-tools/demo_extract_chat cargo test --locked --release --test demo -- --ignored --nocapture
```

Дополнительные сетевые тесты и тесты Vulkan:

```sh
cargo test --locked --bin rivive render_original_maps -- --ignored --nocapture
cargo test --locked --bin rivive live_master -- --ignored --nocapture
cargo test --locked --lib live_map -- --ignored
DDNET_SERVER=/tmp/rivive-server/DDNet-Server cargo test --locked --release stalled_https_mirror_retries_udp_on_original_server -- --ignored
```

Для обратной проверки записей 0.7 укажите `DDNET_CLIENT` и `DDNET_SERVER` и выполните `python3 tests/demo7_reference.py`. Для проверки экспорта MP4 в тесте `demo` добавьте `DDNET_VIDEO_CHECK=1`, для чего нужны `ffmpeg` и `ffprobe`.

**WebSocket.** Для прямой проверки WS соберите оригинальный сервер с `-DWEBSOCKETS=ON` и libwebsockets. Укажите путь к этому `DDNet-Server` в `DDNET_SERVER` и выполните `cargo test --locked --features websockets --test websockets -- --ignored --nocapture`. Тест проверяет подключения игрока и Dummy через TCP на локальной машине, совместное использование карты и получение сообщения. Возможность `websockets` включает `desktop`. Обычные архивы используют UDP.

### Замер FPS в игре

**Linux.** Для сравнения двух готовых клиентов нужны Gamescope, `xdotool`, Python 3, Vulkan и локальный `DDNet-Server` с картой Tutorial. Можно передать один исполняемый файл. Фоновая нагрузка на видеокарту влияет на результат.

```sh
DDNET_SERVER=/tmp/rivive-server/DDNet-Server bash tests/gameplay_benchmark.sh ./previous/rivive ./rivive
```

**Методика.** Скрипт запускает каждый клиент шесть раз, чередуя порядок версий. В отдельном окне 1920x1080 игрок меняет направление и прыгает. VSync и лимиты FPS выключены. Первые две секунды отводятся на прогрев, следующие 16 секунд на замер. Скрипт выводит медианы FPS и времени кадра p95 и p99 по журналам `benchmark_quit`. Сверяйте названия адаптеров и режимы презентации. Счётчик измеряет подготовку кадров в игре. Вывод на физический монитор в этом тесте не измеряется.

**Полноэкранный режим.** Добавьте `RIVIVE_BENCH_ULTRAWIDE=1` перед командой, чтобы запустить тест на виртуальном экране 3440x1440 при 144 Гц. Скрипту понадобится `xprop` для проверки режима окна. Во временном профиле он задаёт `cl_default_zoom 6`, `gfx_high_detail 1` и `gfx_gl_texture_lod_bias -500`. Сравнивайте версии в одном режиме, так как масштаб камеры влияет на видимую часть карты.

### Оконные сценарии `tests/*_gui.sh`

Оконные сценарии запускают собранный `./rivive` в изолированном профиле под Xvfb с драйвером Vulkan и `xdotool`. Части сценариев нужны ImageMagick, Pillow, FFmpeg, `ffprobe`, `cpp`, `dbus-run-session` и `DDNet-Server`.

| Скрипт | Что проверяет |
| --- | --- |
| `bash tests/friends_gui.sh ./rivive` | Выбор языка, поиск и боковая вкладка друзей |
| `COUNTRY_TOUR=1 bash tests/settings_screenshots.sh rivive ./rivive target/flags` | Флаг игрока, отмена, чувствительность, прокрутка и ручной адрес |
| `CUSTOM_BINDS_TOUR=1 SETTINGS_RU=1 bash tests/settings_screenshots.sh rivive ./rivive target/binds` | Перенос цепочки команд, удержание модификатора и проверка сохранённых привязок |
| `PAUSE_TOUR=1 PAUSE_NAV=1 SETTINGS_RU=1 bash tests/settings_screenshots.sh rivive ./rivive target/pause` | Переходы между игрой, настройками и игроками на Tutorial. Задайте абсолютный путь `DDNET_SERVER`. Для DM вместо него задайте `PAUSE_DM=1`, `TEEWORLDS_SERVER` и `TEEWORLDS_MAPS` с картой `ctf1.map` |
| `bash tests/editor_tabs_gui.sh ./rivive` | Вкладки карт, раздельные истории и автоперезагрузка на сервере |
| `DDNET_REFERENCE=/path/to/DDNet bash tests/editor_art_gui.sh ./rivive` | Группы, слои, огибающая, звук и чтение сохранённой карты в DDNet |
| `bash tests/gl_versions_gui.sh ./rivive` | Запросы контекстов GL и GLES, откат и восстановление |
| `bash tests/community_gui.sh ./rivive` | Вкладки сообществ, страны, команды `F1` и сохранение настроек |
| `bash tests/library_gui.sh ./rivive` | Библиотека демо в отдельном профиле |
| `DDNET_VIDEO_CHECK=1 bash tests/ddnet_profile_gui.sh ./rivive` | Перенос профиля и раскладки DDNet, две папки демо, клип и экспорт MP4, повторный запуск |
| `bash tests/audio_recovery_gui.sh ./rivive` | Linux: имитация постоянного `POLLERR` на первом потоке ALSA, проверка одного предупреждения и записи звука после переоткрытия устройства |
| `bash tests/video_recorder_gui.sh ./rivive` | Запись видео из проигрывателя с помощью FFmpeg и `ffprobe` |
| `bash tests/demo_gui.sh ./rivive` | Клипы, клавиши и перемотка на записи 0.7 |
| `bash tests/live_demo_gui.sh ./rivive` | Прямой просмотр растущей записи с локальным сервером |
| `DDNET_VIDEO_CHECK=1 bash tests/demo_controls_gui.sh ./rivive` | Управление проигрывателем и экспорт видео |
| `bash tests/confirmation_gui.sh ./rivive` | Оба вида чата, подтверждение отключения и выхода, сохранность настроек |
| `bash tests/logging_gui.sh ./rivive` | Четыре запуска с одним профилем, раздельные фильтры F1, stdout и файла, добавление строк и очистка при открытии |
| `RIVIVE_FAST_CONSOLE=1 bash tests/zoom_gui.sh ./rivive` | Пределы масштаба, сброс, привязка и быстрая последовательность команд `F1` на сервере 0.7 |
| `bash tests/network_gui.sh ./rivive` | Консоль `F1`, RCON `F2`, добавление, выполнение и удаление варианта голосования через `V`, отсутствие пароля в дампах |
| `bash tests/config_gui.sh ./rivive` | Профили `.cfg`, перезапуск, масштаб и сброс управления Dummy на 0.7 |
| `bash tests/config_reference.sh ./rivive` | Сверка границ и начальных значений 255 числовых настроек с DDNet в [BINDINGS.md](BINDINGS.md) |
| `MANUAL_ADDRESS=1 bash tests/lan7_gui.sh ./rivive` | Ввести адрес вручную, скрыть все строки фильтром, обновить список, проверить `ui_server_address` и подключиться по `Enter` |
| `bash tests/lan_local_gui.sh ./rivive` | Запустить Tutorial из пустой вкладки LAN, повторно подключиться к тому же процессу, отменить и подтвердить смену сервера из паузы |
| `bash tests/prediction_gui.sh ./rivive /tmp/rivive-prediction` | RTT, задержка UDP 88 мс в каждую сторону и кадры прыжка. Для аппаратного прогона задайте `RIVIVE_TEST_GAMESCOPE=1` |
| `DDNET_VIDEO_CHECK=1 bash tests/alert_gui.sh ./rivive` | Закрытие важных предупреждений и сравнение двух экспортов MP4 |
| `bash tests/notifications_gui.sh` | Уведомления D-Bus по интерфейсу `org.freedesktop.Notifications` с локальным сервером |
| `bash tests/editor_gui.sh ./rivive` | Редактор, включая телепорт, ускоритель, отмену и возврат, открытие с диска и тест по `F5` |
| `bash tests/skins7_gui.sh ./rivive` | Сохранение наборов скинов 0.7, перезапуск и оба профиля |
| `DDNET_SERVER=/tmp/rivive-server/DDNet-Server bash tests/sixup_gui.sh ./rivive` | Протокол 0.7, скины 0.7 и запись демо. `DDNET_VIDEO_CHECK=1` проверяет экспорт с внешней текстурой. `DDNET_EXPORT_GUI=1` запускает экспорт из библиотеки и проверяет размер кадра через `ffprobe` |
