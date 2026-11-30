# Установка purr-pause в GNU/Linux

Бинарник не входит в репозитории Debian, поэтому основной путь — локальная установка без GTK.

Скрипт `install.sh` кладёт собранный `purr-pause` в `~/.local/bin` и файл `purr-pause.desktop` в `~/.local/share/applications/`. Так запускается из меню приложений и из PATH без root.

Пример: `packaging/install.sh ./purr-pause-x86_64` или путь к `target/release/purr-pause`.

Скрипт `build-deb.sh` собирает тонкий локальный `.deb` через `dpkg-deb`, без debhelper и без публикации в Debian. Это удобно для одной машины, когда хочется поставить пакет в `/usr`.

Пример: `packaging/build-deb.sh ./purr-pause-x86_64`. Готовый файл появляется в корне репозитория; его не коммитят.

Для ежедневной разработки и обновлений после `cargo build --release` достаточно снова вызвать `install.sh`.