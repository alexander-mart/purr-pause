# Установка purr-pause в GNU/Linux
Бинарник не в Debian: ставим локально, без GTK и без root для обычной работы.
`install.sh` копирует исполняемый файл в `~/.local/bin` и `.desktop` в `~/.local/share/applications/`.
Пункт меню получает имя с версией из `Cargo.toml`, значок `purr-pause` из темы hicolor и полный путь к этому бинарнику.
Скрипт кладёт значки 48 и 256 в `~/.local/share/icons/hicolor` и обновляет кэш значков.
Если в `~/.config/plank` уже есть лаунчер purr-pause, скрипт ставит ему `Icon=purr-pause` и этот desktop-файл.
Вызов: `packaging/install.sh ПУТЬ_К_БИНАРНИКУ` (например `target/release/purr-pause`).
Скрипт обновляет кэш меню через `update-desktop-database`, если утилита есть.
`build-deb.sh` собирает тонкий локальный `.deb` утилитой `dpkg-deb`, без debhelper.
Пакет кладёт бинарник в `/usr/bin` и desktop в `/usr/share/applications/`; в Debian не выкладывается.
Вызов: `packaging/build-deb.sh ПУТЬ_К_БИНАРНИКУ`; артефакт `.deb` в корне репозитория не коммитится.
Для ежедневных обновлений после сборки достаточно снова запустить `install.sh`.