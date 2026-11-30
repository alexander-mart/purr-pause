# Установка purr-pause в GNU/Linux
Бинарник не в Debian: ставим локально, без GTK и без root для обычной работы.
`install.sh` копирует исполняемый файл в `~/.local/bin` и `.desktop` в `~/.local/share/applications/`.
Так появляется пункт меню и команда `purr-pause` в PATH после `~/.local/bin`.
Вызов: `packaging/install.sh ПУТЬ_К_БИНАРНИКУ` (например `target/release/purr-pause`).
Скрипт обновляет кэш меню через `update-desktop-database`, если утилита есть.
`build-deb.sh` собирает тонкий локальный `.deb` утилитой `dpkg-deb`, без debhelper.
Пакет кладёт бинарник в `/usr/bin` и desktop в `/usr/share/applications/`; в Debian не выкладывается.
Вызов: `packaging/build-deb.sh ПУТЬ_К_БИНАРНИКУ`; артефакт `.deb` в корне репозитория не коммитится.
Для ежедневных обновлений после сборки достаточно снова запустить `install.sh`.