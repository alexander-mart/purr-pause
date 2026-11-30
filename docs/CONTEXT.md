# purr-pause — контекст проекта

Единый источник правды для агентов и handoff (см. `.cursor/rules/workflow.mdc`).

## Назначение

Лёгкое нативное напоминание о перерыве для GNU/Linux: без Qt, GTK и Electron. Спека — `docs/SPEC-mvp-v0.0.1.md`. Версия пакета: `Cargo.toml` (`0.0.2`).

## Презентер и платформа

- **X11:** основной путь отрисовки (`src/present/x11.rs`): pixmap, PutImage, учёт глубины и stride, полноэкранная фаза с захватом клавиатуры.
- **Wayland:** заготовки в зависимостях; MVP ориентирован на X11 там, где он доступен.
- Рисование кота и подписей — программный blit в буфер, `src/present/`.

## Конфиг и RDF

- Конфиг EDN-LD: `~/.config/purr-pause/config.edn`, обязательный `:context`, префикс `urn:purr-pause:config:`.
- У каждой настройки в тестовом/дефолтном контексте есть русские `rdfs:comment` (`src/config.rs`, тест `described_context_loads`).

## CLI

- Флаги CLI (`src/cli.rs`) **перекрывают** значения из файла до старта цикла перерывов; приоритет у аргументов командной строки.

## Подписи на экране

- Русские подписи фаз перерыва по `RhythmSnapshot` (`src/present/overlay.rs`, шрифт 5×7 в `src/present/font.rs`) — закоммичены и запушены.

## Установка (GNU/Linux, без GTK)

- `packaging/install.sh` — пользовательская XDG-установка: бинарник в `~/.local/bin`, `.desktop` в `~/.local/share/applications/`, при наличии — `update-desktop-database`.
- `packaging/build-deb.sh` — локальный тонкий `.deb` (`dpkg-deb`, не debhelper, не upload в Debian): `/usr/bin/purr-pause`, desktop в `/usr/share/applications/`.
- `packaging/README.md` — когда какой способ использовать.

## Кот: анимация и арт

- **Анимированная «ходьба» кота не подключена** в рантайме.
- Шесть **статичных** прототипов кадров лежат у пользователя в `/tmp/purr-pause-cat-prototypes` (стили: poster, ink, geometric).
- **Пиксельная пара** (отдельный арт-набор) **не сделана**.

## Тесты и сборка

- `cargo test` — юнит-тесты ритма, CLI, конфига, X11 pack/stride, подписей, кота.
- Релизный бинарник собирается локально; в дереве может быть артефакт `purr-pause-x86_64` (не в git).

## Следующие логичные шаги

- Выбор и интеграция спрайтов/анимации кота из прототипов.
- Доводка Wayland-презентера при необходимости.
- Звук (PipeWire/ALSA) по спеке — по мере готовности ядра.