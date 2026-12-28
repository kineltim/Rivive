use super::*;
use crate::desktop::ui::dialog;

fn size(bytes: u64) -> String {
    if bytes > 1048576 {
        format!("{:.2} MiB", bytes as f64 / 1048576.)
    } else {
        format!("{:.2} KiB", bytes as f64 / 1024.)
    }
}

pub(super) fn sidebar(c: &Canvas, app: &App, x: f32, e: &Entry) {
    let tr = language(app.locale);
    let Some(info) = &e.info else {
        if e.loaded {
            c.outlined(tr("Created", "Создано"), x + 7., 96., 15, WHITE);
            c.outlined(&e.date, x + 7., 117., 13, WHITE);
        }
        return;
    };
    let h = &info.header;
    let line = |x, y, w, label: &str, value: &str| {
        c.outlined(label, x, y, 15, WHITE);
        c.outlined(&fit(c, value, w, 13), x, y + 21., 13, WHITE);
    };
    let x = x + 7.;
    line(x, 96., 148., tr("Created", "Создано"), &e.date);
    line(x + 152., 96., 80., tr("Size", "Размер"), &size(e.size));
    line(x, 144., 148., tr("Type", "Тип"), &h.kind);
    line(
        x + 152.,
        144.,
        80.,
        tr("Version", "Версия"),
        &h.version.to_string(),
    );
    line(
        x,
        192.,
        148.,
        tr("Length", "Длина"),
        &format!("{:02}:{:02}", h.seconds / 60, h.seconds % 60),
    );
    line(
        x + 152.,
        192.,
        80.,
        tr("Markers", "Метки"),
        &info.markers.to_string(),
    );
    line(x, 240., 232., tr("Netversion", "Протокол"), &h.net_version);
    line(x, 302., 232., tr("Map", "Карта"), &h.map_name);
    line(
        x,
        350.,
        232.,
        tr("Map size", "Размер карты"),
        &if h.map_size == 0 {
            app.locale.in_context("Demo details")("map not included", "карта не встроена").into()
        } else {
            size(h.map_size as u64)
        },
    );
    if let Some(sha) = info.sha {
        let digest = sha.iter().map(|b| format!("{b:02x}")).collect::<String>();
        c.outlined("SHA-256", x, 398., 15, WHITE);
        for i in 0..4 {
            let row = &digest[i * 16..(i + 1) * 16];
            c.outlined(row, x, 419. + i as f32 * 18., 13, WHITE);
        }
    } else {
        line(x, 398., 232., "CRC32", &format!("{:08x}", h.crc));
    }
}
pub(super) fn show(c: &Canvas, app: &App, mouse: Vec2, e: &Entry) -> bool {
    let tr = language(app.locale);
    let k = &app.keys;
    dialog::frame(
        c,
        tr("Demo details", "Сведения о записи"),
        BLACK.with_alpha(0.5),
    );
    if dialog::action(c, dialog::SINGLE, mouse, tr("Ok", "Ок")) && k.clicked()
        || k.pressed(KeyCode::Escape)
        || k.pressed(KeyCode::F6)
        || k.enter()
    {
        return false;
    }
    let Some(info) = &e.info else {
        dialog::line(
            c,
            if e.loaded {
                tr("Unsupported recording", "Запись не поддерживается")
            } else {
                tr("Loading…", "Загрузка…")
            },
            350.,
            20,
            WHITE,
        );
        return true;
    };
    let h = &info.header;
    let map_size = if h.map_size == 0 {
        tr("Map not included", "Карта не встроена").into()
    } else {
        size(h.map_size as u64)
    };
    let (digest, value) = if let Some(sha) = info.sha {
        (
            "SHA-256",
            sha.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        )
    } else {
        ("CRC32", format!("{:08x}", h.crc))
    };
    dialog::line(c, &e.filename, 270., 18, WHITE);
    for (i, (label, value)) in [
        (tr("Recorded", "Дата записи"), h.timestamp.replace('_', " ")),
        (tr("File size", "Размер файла"), size(e.size)),
        (
            tr("Duration", "Длительность"),
            format!("{:02}:{:02}", h.seconds / 60, h.seconds % 60),
        ),
        (tr("Markers", "Метки"), info.markers.to_string()),
        (
            tr("Format", "Формат"),
            format!("{}  ·  v{}", h.kind, h.version),
        ),
        (tr("Protocol", "Протокол"), h.net_version.clone()),
        (tr("Map", "Карта"), h.map_name.clone()),
        (tr("Map size", "Размер карты"), map_size),
    ]
    .iter()
    .enumerate()
    {
        let x = 156. + (i / 4) as f32 * 364.;
        let y = 302. + (i % 4) as f32 * 30.;
        c.rounded(
            Rect::new(x - 4., y - 19., 350., 26.),
            4.,
            BLACK.with_alpha(0.17),
        );
        c.outlined(label, x + 3., y, 16, WHITE);
        c.outlined(&fit(c, value, 205., 15), x + 135., y, 15, WHITE);
    }
    dialog::line(c, digest, 429., 16, WHITE);
    dialog::line(c, &value, 452., 15, WHITE);
    true
}
