# Rivive 0.10.66 (альфа-тест)

**Клиент проходит альфа-тестирование.** Возможны ошибки в игре, интерфейсе и совместимости с серверами. Новости Rivive доступны в главном меню по клавише `N`.

[Скачать для Windows x64 (.zip)](https://github.com/kineltim/Rivive/releases/latest/download/rivive-windows-x64.zip) | [Скачать для Linux x64 (.tar.gz)](https://github.com/kineltim/Rivive/releases/latest/download/rivive-linux-x64.tar.gz) | [Все выпуски и SHA-256](https://github.com/kineltim/Rivive/releases)

Клиент Rivive написан на Rust для серверов DDNet с поддержкой Teeworlds 0.6 и частичной поддержкой 0.7. Номер выпуска Rivive не зависит от версии сетевого протокола. Порт основан на [DDNet 20.4, ревизия `81a2cb137`](https://github.com/ddnet/ddnet/tree/81a2cb137033e75048ef3427432bc381720f6766). Клиент собирается через Cargo без CMake и без привязок к коду DDNet на C++. Перенос продолжается, смотрите [реестр переноса](docs/PORT.md) и [оставшиеся задачи](docs/REMAINING.md).

![Игра на локальном DDNet-Server 20.4, карта Tutorial](docs/images/game-hud.png)

## Быстрый старт

Распакуйте архив для своей системы. Для графики нужен драйвер с поддержкой Vulkan. Ресурсы уже встроены в клиент.

- **Windows x64.** Откройте папку `Rivive` и запустите `rivive.exe`. Если отсутствует `VCRUNTIME140.dll`, установите [Microsoft Visual C++ Redistributable x64](https://aka.ms/vs/17/release/vc_redist.x64.exe). Сборка не подписана цифровой подписью.
- **Linux x64.** В каталоге с архивом выполните `tar -xzf rivive-linux-x64.tar.gz`, затем `./Rivive/rivive`. Сборка рассчитана на glibc и использует ALSA, `libudev`, D-Bus и Vulkan.

### Сборка из исходников

Установите [зависимости сборки](docs/DEVELOPMENT.md#сборка-из-исходников) для Linux, включая Cargo, `pkg-config`, ALSA, `libudev` и `libdbus-1`, затем соберите клиент:

```sh
git clone https://github.com/kineltim/Rivive.git
cd Rivive
cargo build --release --locked
install -m755 target/release/rivive ./rivive
./rivive
```

- **Графика и окно.** В сборках из `main` доступны Vulkan и OpenGL, на Linux также OpenGL ES 3, на Windows DirectX 11 через ANGLE и DirectX 12. В Linux поддерживаются Wayland и X11, для OpenGL и OpenGL ES нужен EGL. Выбор в разделе "Графика" применяется после перезапуска. В опубликованных архивах `v0.10.51` доступен только Vulkan.
- **Системные библиотеки.** Для запуска нужны ALSA и `libudev`, даже если звук выключен и геймпад не подключён. Без устройства вывода звука клиент продолжит работать.

### Подключение к серверу по протоколам 0.6 и 0.7

- В главном меню нажмите `P` или `Enter`. В браузере выберите сервер или введите адрес в нижней строке и нажмите `Enter`.
- Если сервер поддерживает оба протокола, выберите строку и нажмите `Ctrl+P`, чтобы переключиться между 0.6 и 0.7.
- Из терминала обычный адрес подключает по 0.6, а префикс `tw-0.7+udp://` подключает по 0.7:

```sh
./rivive 127.0.0.1:8303 --name Nikita --skin bluekitty
./rivive tw-0.7+udp://127.0.0.1:8303 --skin7 fox
./rivive --info tw-0.7+udp://127.0.0.1:8303
./rivive --help
```

Также доступны сборка без графики и звука с флагом `--no-default-features` и запуск с параметрами `--headless --frames N`. Подробности описаны в [руководстве по сборке](docs/DEVELOPMENT.md#сборка-без-графики-и-звука).

## Документация

Полное оглавление материалов находится в [docs/README.md](docs/README.md).

### Руководства пользователя

| Документ | Содержание |
| --- | --- |
| [Браузер серверов и подключение](docs/guide/BROWSER.md) | Список серверов, выбор 0.6 или 0.7, сообщества, фильтры, финиши, избранное, друзья, локальная сеть и пинг |
| [Управление и устройства ввода](docs/guide/CONTROLS.md) | Захват мыши, горячие клавиши, панель привязок по `Ctrl+F1`, геймпад в Linux, сенсорное управление |
| [Интерфейс, HUD, чат и статистика](docs/guide/INTERFACE.md) | 11 разделов настроек, темы фона, пути файлов XDG, меню паузы, HUD, подписи, линия хука, чат, таблица по `Tab`, статистика, скриншоты, голосования, уведомления D-Bus |
| [Игровой процесс, режимы 0.7, камера и AntiPing](docs/guide/GAMEPLAY.md) | Режимы 0.7 DM, TDM, CTF, LMS и LTS, готовность, `whisper`, масштаб, динамическая камера, зритель и Multiview, физика, Telegun, псевдофлай, AntiPing и графики |
| [Игра с Dummy](docs/guide/DUMMY.md) | Подключение по `F7`, переключение по `X`, удержание действий, копирование по `C`, автоматический молоток по `H`, раздельное управление |
| [Профиль, флаги и скины 0.6 и 0.7](docs/guide/SKINS-AND-PROFILE.md) | Профиль игрока, флаги стран, локальные и сетевые скины 0.6, редактор составных скинов 0.7, наборы JSON и текстуры |
| [Демо, экспорт видео и призраки](docs/guide/DEMOS-AND-GHOSTS.md) | Библиотека демо по `D`, проигрыватель, прямой просмотр, нарезка клипов, конвертация из 0.7 в 0.6, автозапись, повторы по `F12`, экспорт MP4, призраки по `G` |
| [Редактор карт и локальная игра](docs/guide/EDITOR-AND-LOCAL.md) | Редактор по `E`, вкладки карт, кисти, автосохранение, тест по `F5`, локальная игра по `Shift+F5` в редакторе, Frost Sprint, Portal Run, телепорт к прицелу |
| [Графика, Vulkan, шрифты и звук](docs/guide/AUDIO-AND-GRAPHICS.md) | Режимы окна, видеорежимы, выбор видеокарты, сглаживание, фон карты, резервные шрифты, микшер по `F9`, стереозвук и звуковые слои карт |
| [Консоль, привязки, RCON и сеть](docs/guide/CONSOLE-AND-NETWORK.md) | Локальная консоль по `F1`, `bind`, `toggle` и `+toggle`, профили `.cfg`, RCON по `F2`, переподключение через `/timeout`, порты, загрузка карт по HTTPS и UDP |

### Разработка и сверка с DDNet 20.4

| Документ | Содержание |
| --- | --- |
| [Сборка, архитектура, ограничения и проверки](docs/DEVELOPMENT.md) | Зависимости, режимы сборки, модули `src/`, ограничения и все команды тестирования |
| [Реестр переноса](docs/PORT.md) | Таблица сценариев DDNet 20.4, сверка физики по тикам и воспроизведение проверок |
| [Журнал проверок выпусков](docs/PORT-LOG.md) | Результаты проверок клиента по версиям |
| [Оставшиеся задачи](docs/REMAINING.md) | Открытые задачи и статус переноса |
| [Сверка браузера](docs/BROWSER.md) | Эталонная сверка сортировки, задержки и фильтров браузера с DDNet на C++ |
| Автоматические реестры | [CLIENT.md](docs/CLIENT.md), [INTERFACES.md](docs/INTERFACES.md), [BINDINGS.md](docs/BINDINGS.md), [MENUS.md](docs/MENUS.md), [PROTOCOL.md](docs/PROTOCOL.md), [WORLD.md](docs/WORLD.md) |

## Происхождение и лицензии

**Значки интерфейса.** [Font Awesome Free 6.7.2 Solid](https://github.com/FortAwesome/Font-Awesome/tree/6.7.2) от Fonticons, Inc. распространяется на условиях [SIL Open Font License 1.1](assets/fontawesome-license.txt).

Rivive основан на исходниках Teeworlds, DDRace и DDNet. Авторы оригинала включают Magnus Auvinen, Shereef Marzouk, Dennis Felsing и других участников. Уведомления и лицензии сохранены в [LICENSE.txt](LICENSE.txt).

Из дерева DDNet взяты стандартная раскладка сенсорных кнопок, таблица частот Хаффмана, форматы и константы протокола, шрифт DejaVu Sans, игровые текстуры, частицы, эмоции, стрелка и значки приоритета крюка, тема `heavens_night.map`, ресурсы карт, [скины](assets/skins-license.txt) и [набор тайлов comfort](assets/entities-license.txt) автора louis. В `assets/audio` все 115 образцов звуковых наборов от 0 до 39 из `datasrc/content.py` преобразованы из WavPack в моно PCM s16le с частотой 24 кГц. Музыка меню из набора 40 хранится в `assets/music.pcm` в формате стерео 24 кГц. На снимке игры показана карта Tutorial авторов unique2 и Alisa. Для материалов CC BY-SA 3.0 действует [лицензия с указанием авторства и сохранением условий](https://creativecommons.org/licenses/by-sa/3.0/).
