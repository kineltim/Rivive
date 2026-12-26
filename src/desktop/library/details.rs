use super::*;

fn size(bytes: u64) -> String {
    if bytes >= 1048576 {
        format!("{:.2} MiB", bytes as f64 / 1048576.)
    } else {
        format!("{:.2} KiB", bytes as f64 / 1024.)
    }
}

pub(super) fn sidebar(c: &Canvas, app: &App, x: f32, e: &Entry) {
    let tr = language(app.ru);
    let Some(info) = &e.info else {
        if e.loaded {
            c.outlined(
                tr("Invalid demo", "Ошибка чтения демо"),
                x + 8.,
                103.,
                15,
                WHITE,
            );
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
            tr("map not included", "карта не встроена").into()
        } else {
            size(h.map_size as u64)
        },
    );
    if let Some(sha) = info.sha {
        let digest = sha.iter().map(|b| format!("{b:02x}")).collect::<String>();
        line(x, 398., 232., "SHA256", &digest);
    } else {
        line(x, 398., 232., "CRC32", &format!("{:08x}", h.crc));
    }
}
pub(super) fn show(c: &Canvas, app: &App, mouse: Vec2, e: &Entry) -> bool {
    let tr = language(app.ru);
    let k = &app.keys;
    c.rounded(Rect::new(93., 68., 838., 573.), 14., BLACK.with_alpha(0.85));
    text(
        c,
        tr("Demo details", "Сведения о записи"),
        127.,
        125.,
        30,
        WHITE,
    );
    if button(
        k,
        c,
        Rect::new(705., 89., 192., 44.),
        tr("Back   Esc", "Назад   Esc"),
        mouse,
        false,
    ) || k.pressed(KeyCode::Escape)
        || k.pressed(KeyCode::F6)
        || k.enter()
    {
        return false;
    }
    let Some(info) = &e.info else {
        text(
            c,
            if e.loaded {
                tr("Unsupported recording", "Запись не поддерживается")
            } else {
                tr("Loading…", "Загрузка…")
            },
            127.,
            184.,
            20,
            MINT,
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
    for (i, (label, value)) in [
        (tr("File", "Файл"), e.filename.clone()),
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
        let y = 179. + i as f32 * 41.;
        if i % 2 == 0 {
            c.rounded(
                Rect::new(120., y - 26., 784., 38.),
                5.,
                WHITE.with_alpha(0.065),
            );
        }
        text(c, label, 135., y, 18, MUTED);
        text(c, &fit(c, value, 525., 18), 354., y, 18, WHITE);
    }
    text(c, digest, 135., 553., 17, MINT);
    text(c, &value, 135., 589., 16, WHITE);
    true
}
