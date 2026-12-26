# Проверка числовых настроек F1 и привязок

Из [реестра имён](INTERFACES.md) выбраны настройки с поддержкой F1 и bind, объявленные через `MACRO_CONFIG_INT` в `engine/shared/config_variables.h` ревизии `81a2cb137` для Linux x86-64. Проверка запускает собранный клиент в Xvfb с пустым профилем. Значение берётся из ответа на `reset`, границы из сообщения о недопустимом числе в `+toggle`. Затем проверяется, что привязка принимает обе границы и отклоняет числа на единицу за каждой из них. В таблице приведены все расхождения. В скобках указан диапазон.

Проверено 228 настроек. У 214 совпадают и исходное значение, и обе границы. Расхождений — 14. Это сравнение чисел, игровое поведение проверяется отдельно.

| Настройка | DDNet | Rivive |
| --- | ---: | ---: |
| [`cl_antiping`](../../ddnet/src/engine/shared/config_variables.h#L20) | 0 (0…1) | 1 (0…1) |
| [`cl_predict_events`](../../ddnet/src/engine/shared/config_variables.h#L17) | 0 (0…1) | 1 (0…1) |
| [`cl_refresh_rate_inactive`](../../ddnet/src/engine/shared/config_variables.h#L342) | 120 (0…10000) | 60 (0…10000) |
| [`cl_show_votes_after_voting`](../../ddnet/src/engine/shared/config_variables.h#L96) | 0 (0…1) | 1 (0…1) |
| [`cl_showfps`](../../ddnet/src/engine/shared/config_variables.h#L98) | 0 (0…1) | 1 (0…1) |
| [`cl_sub_tick_aiming`](../../ddnet/src/engine/shared/config_variables.h#L28) | 0 (0…1) | 1 (0…1) |
| [`cl_video_showhud`](../../ddnet/src/engine/shared/config_variables.h#L311) | 0 (0…1) | 1 (0…1) |
| [`gfx_fullscreen`](../../ddnet/src/engine/shared/config_variables.h#L424) | 1 (0…3) | 0 (0…3) |
| [`gfx_screen_height`](../../ddnet/src/engine/shared/config_variables.h#L418) | 0 (0…0) | 0 (0…65535) |
| [`gfx_screen_refresh_rate`](../../ddnet/src/engine/shared/config_variables.h#L419) | 0 (0…0) | 0 (0…2000) |
| [`gfx_screen_width`](../../ddnet/src/engine/shared/config_variables.h#L417) | 0 (0…0) | 0 (0…65535) |
| [`snd_background_music_volume`](../../ddnet/src/engine/shared/config_variables.h#L405) | 30 (0…100) | 0 (0…100) |
| [`snd_chat_volume`](../../ddnet/src/engine/shared/config_variables.h#L402) | 30 (0…100) | 100 (0…100) |
| [`snd_game_volume`](../../ddnet/src/engine/shared/config_variables.h#L403) | 30 (0…100) | 100 (0…100) |

Запуск из `rust-client` — `bash tests/config_reference.sh ./rivive`. Для обновления после проверки расхождений добавьте `--update`. Необходимы Xvfb, xdotool, Python 3, cpp и Vulkan.
