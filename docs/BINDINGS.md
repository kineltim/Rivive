# Проверка числовых настроек F1 и привязок

Из [реестра имён](INTERFACES.md) выбраны настройки с поддержкой F1 и bind, объявленные через `MACRO_CONFIG_INT` в `engine/shared/config_variables.h` ревизии `81a2cb137` для Linux x86-64. Проверка запускает собранный клиент в Xvfb с пустым профилем. Значение берётся из ответа на `reset`, границы из сообщения о недопустимом числе в `+toggle`. Затем проверяется, что привязка принимает обе границы и отклоняет числа на единицу за каждой из них. В таблице приведены все расхождения. В скобках указан диапазон.

Проверено 255 настроек. У 246 совпадают и исходное значение, и обе границы. Расхождений — 9. Это сравнение чисел, игровое поведение проверяется отдельно.

| Настройка | DDNet | Rivive |
| --- | ---: | ---: |
| [`cl_antiping`](../../ddnet/src/engine/shared/config_variables.h#L20) | 0 (0…1) | 1 (0…1) |
| [`cl_config_version`](../../ddnet/src/engine/shared/config_variables.h#L761) | 0 (0…0) | 0 (0…2147483647) |
| [`cl_predict_events`](../../ddnet/src/engine/shared/config_variables.h#L17) | 0 (0…1) | 1 (0…1) |
| [`cl_sub_tick_aiming`](../../ddnet/src/engine/shared/config_variables.h#L28) | 0 (0…1) | 1 (0…1) |
| [`gfx_fullscreen`](../../ddnet/src/engine/shared/config_variables.h#L424) | 1 (0…3) | 0 (0…3) |
| [`gfx_render_thread_count`](../../ddnet/src/engine/shared/config_variables.h#L802) | 3 (0…0) | 3 (0…2147483647) |
| [`gfx_screen_height`](../../ddnet/src/engine/shared/config_variables.h#L418) | 0 (0…0) | 0 (0…65535) |
| [`gfx_screen_refresh_rate`](../../ddnet/src/engine/shared/config_variables.h#L419) | 0 (0…0) | 0 (0…2000) |
| [`gfx_screen_width`](../../ddnet/src/engine/shared/config_variables.h#L417) | 0 (0…0) | 0 (0…65535) |

Запуск из `rust-client` — `bash tests/config_reference.sh ./rivive`. Для обновления после проверки расхождений добавьте `--update`. Необходимы Xvfb, xdotool, Python 3, cpp и Vulkan.
