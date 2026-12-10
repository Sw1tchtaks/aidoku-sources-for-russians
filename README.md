<div align="center">

# Aidoku for Russians

Русскоязычные источники манги и ранобэ для [Aidoku](https://aidoku.app)

[![Добавить в Aidoku](https://img.shields.io/badge/%D0%94%D0%BE%D0%B1%D0%B0%D0%B2%D0%B8%D1%82%D1%8C%20%D0%B2-Aidoku-ff2d55?style=for-the-badge)](https://sw1tchtaks.github.io/aidoku-sources-for-russians/)

</div>

## Установка

Откройте [страницу установки](https://sw1tchtaks.github.io/aidoku-sources-for-russians/) на iPhone или iPad — она добавит этот список и [Aidoku Community](https://github.com/Aidoku-Community/sources) с MangaLib, ReManga и Desu.

Вручную: **Настройки → Список источников → +**

```text
https://sw1tchtaks.github.io/aidoku-sources-for-russians/index.min.json
```

## Источники

| | Сайт | Контент | |
| --- | --- | --- | --- |
| [Senkuro](sources/ru.senkuro/) | [senkuro.com](https://senkuro.com) | манга, манхва, маньхуа | |
| [Senkognito](sources/ru.senkognito/) | [senkognito.com](https://senkognito.com) | 18+ | |
| [InkStory](sources/ru.inkstory/) | [inkstory.net](https://inkstory.net) | манга, манхва, маньхуа | |
| [MangaBuff](sources/ru.mangabuff/) | [mangabuff.ru](https://mangabuff.ru) | манга, манхва, маньхуа | |
| [ReadManga](sources/ru.readmanga/) | [a.zazaza.me](https://a.zazaza.me) | манга | вход через WebView |
| [AllHentai](sources/ru.allhentai/) | [20.allhen.online](https://20.allhen.online) | 18+ | вход через WebView |
| [RanobeHub](sources/ru.ranobehub/) | [ranobehub.org](https://ranobehub.org) | ранобэ | |
| [Ранобэ.рф](sources/ru.ranoberf/) | [ранобе.рф](https://xn--80acm4afj.xn--p1ai) | ранобэ | |
| [Ranobes](sources/ru.ranobes/) | [ranobes.com](https://ranobes.com) | ранобэ | проверка браузера |

Домен и вход меняются в настройках источника в Aidoku.

### Россия и VPN

Все источники работают и из России, и через VPN. Особенности:

- **Senkuro** — в России `api.senkuro.me`, за рубежом `api.senkuro.com`; переключается сам.
- **MangaBuff** — зеркала `wss` из-за рубежа часто отвечают `403`, лучше `mangabuff.ru`.
- **Ranobes** — при ошибке `429` пройдите проверку: Настройки → Ranobes → WebView.

<sub>Проверено 30 ноября 2026</sub>

## Сборка

```bash
rustup target add wasm32-unknown-unknown
cargo install --git https://github.com/Aidoku/aidoku-rs aidoku-cli
cd sources/ru.senkuro && aidoku package
```

Пуш в `main` собирает пакеты и публикует список на GitHub Pages.

<sub>MIT · Не связан с сайтами-источниками и разработчиками Aidoku</sub>
