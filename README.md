# Aidoku for Russians

[![Добавить в Aidoku](https://img.shields.io/badge/%D0%94%D0%BE%D0%B1%D0%B0%D0%B2%D0%B8%D1%82%D1%8C%20%D0%B2-Aidoku-ff2d55?style=for-the-badge)](https://sw1tchtaks.github.io/aidoku-sources-for-russians/)

Русскоязычные источники манги и ранобэ для [Aidoku](https://aidoku.app).

## Установка

Откройте [страницу установки](https://sw1tchtaks.github.io/aidoku-sources-for-russians/) на iPhone или iPad — оттуда добавляется этот список и [Aidoku Community](https://github.com/Aidoku-Community/sources) (MangaLib, ReManga, Desu и др.).

Вручную: `Настройки` → `Список источников` → `+`

```text
https://sw1tchtaks.github.io/aidoku-sources-for-russians/index.min.json
```

```text
https://aidoku-community.github.io/sources/index.min.json
```

## Источники

| Источник | Сайт | Версия | Содержимое | Примечание |
| --- | --- | :---: | --- | --- |
| [Senkuro](sources/ru.senkuro/) | [senkuro.com](https://senkuro.com) | v17 | манга, манхва, маньхуа | |
| [Senkognito](sources/ru.senkognito/) | [senkognito.com](https://senkognito.com) | v16 | 18+ | |
| [InkStory](sources/ru.inkstory/) | [inkstory.net](https://inkstory.net) | v7 | манга, манхва, маньхуа | |
| [MangaBuff](sources/ru.mangabuff/) | [mangabuff.ru](https://mangabuff.ru) | v8 | манга, манхва, маньхуа | |
| [ReadManga](sources/ru.readmanga/) | [a.zazaza.me](https://a.zazaza.me) | v10 | манга | beta, вход через WebView |
| [AllHentai](sources/ru.allhentai/) | [20.allhen.online](https://20.allhen.online) | v9 | 18+ | beta, вход через WebView |
| [RanobeHub](sources/ru.ranobehub/) | [ranobehub.org](https://ranobehub.org) | v4 | ранобэ | |
| [Ранобэ.рф](sources/ru.ranoberf/) | [ранобе.рф](https://xn--80acm4afj.xn--p1ai) | v5 | ранобэ | |
| [Ranobes](sources/ru.ranobes/) | [ranobes.com](https://ranobes.com) | v8 | ранобэ | проверка браузера в WebView |

## Россия и VPN

Проверено 30 ноября 2026 года. Домен и вход меняются в настройках источника.

| Источник | Россия | Вне России | Заметки |
| --- | --- | --- | --- |
| Senkuro | `api.senkuro.me` | `api.senkuro.com` | переключается сам |
| Senkognito | `api.senkognito.com` | тот же | резерв `api.senkuro.com` |
| InkStory | `inkstory.net` | тот же | API `api.inuko.me` |
| MangaBuff | `mangabuff.ru` | тот же | зеркала `wss` извне часто дают `403` |
| ReadManga | `a.zazaza.me` | тот же или `readmanga.me` | скрытые главы требуют вход |
| AllHentai | `20.allhen.online` | тот же | скрытые главы требуют вход |
| RanobeHub | `ranobehub.org` | тот же | |
| Ранобэ.рф | `ранобе.рф` | тот же | старый `ранобэ.рф` — запасной |
| Ranobes | `ranobes.com` | тот же | при `429` пройдите проверку: Настройки → Ranobes → WebView |

## Сборка

```bash
rustup target add wasm32-unknown-unknown
cargo install --git https://github.com/Aidoku/aidoku-rs aidoku-cli
cd sources/ru.senkuro && aidoku package
```

Код источников — `sources/`, общий — `templates/`. Пуш в `main` собирает пакеты и публикует список на GitHub Pages.

## Лицензия

MIT. Проект не связан с сайтами-источниками и разработчиками Aidoku.
