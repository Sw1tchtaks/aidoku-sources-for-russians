# Aidoku Sources for Russians

[![Добавить в Aidoku](https://img.shields.io/badge/%D0%94%D0%BE%D0%B1%D0%B0%D0%B2%D0%B8%D1%82%D1%8C%20%D0%B2-Aidoku-ff2d55?style=for-the-badge)](https://sw1tchtaks.github.io/aidoku-sources-for-russians/)

Русскоязычные источники для [Aidoku](https://aidoku.app) на iPhone и iPad.

## Установка

Нажмите кнопку выше — на странице есть кнопки для добавления сразу двух списков: этого и [Aidoku Community Sources](https://github.com/Aidoku-Community/sources) (MangaLib, ReManga, Desu и другие). Aidoku принимает по одному списку за раз, поэтому кнопка «Добавить оба списка» работает в два нажатия.

Или добавьте списки вручную: `Настройки` → `Список источников` → `+`.

```text
https://sw1tchtaks.github.io/aidoku-sources-for-russians/index.min.json
```

```text
https://aidoku-community.github.io/sources/index.min.json
```

После установки списка выберите и установите нужные источники в Aidoku. Новые версии публикуются по тому же адресу автоматически.

## Источники

| Источник | Сайт | Версия | Статус | Содержимое |
| --- | --- | :---: | --- | --- |
| [AllHentai](sources/ru.allhentai/) | [20.allhen.online](https://20.allhen.online) | v9 | beta, вход через WebView | манга 18+ |
| [Senkuro](sources/ru.senkuro/) | [senkuro.com](https://senkuro.com) | v17 | работает | манга, манхва, маньхуа, комиксы |
| [Senkognito](sources/ru.senkognito/) | [senkognito.com](https://senkognito.com) | v16 | работает | отдельный хентай-каталог Senkognito |
| [ReadManga](sources/ru.readmanga/) | [a.zazaza.me](https://a.zazaza.me) | v10 | beta, вход через WebView | манга |
| [InkStory](sources/ru.inkstory/) | [inkstory.net](https://inkstory.net) | v7 | работает | манга, манхва, маньхуа |
| [MangaBuff](sources/ru.mangabuff/) | [mangabuff.ru](https://mangabuff.ru) | v8 | работает | манга, манхва, маньхуа |
| [Ranobes](sources/ru.ranobes/) | [ranobes.com](https://ranobes.com) | v8 | проверка браузера (WebView) | ранобэ |
| [RanobeHub](sources/ru.ranobehub/) | [ranobehub.org](https://ranobehub.org) | v4 | работает | ранобэ |
| [Ранобэ.рф](sources/ru.ranoberf/) | [ранобе.рф](https://xn--80acm4afj.xn--p1ai) | v5 | работает | ранобэ |

## Россия и VPN

Проверено 30 ноября 2026 года. Проверялись рабочие страницы каталога, поиск, главы и изображения/тексты.

| Источник | Россия | Вне России / VPN | Что выбрать |
| --- | --- | --- | --- |
| AllHentai | `20.allhen.online` | тот же домен | менять адрес вручную только при официальном переезде; часть скрытых/удалённых глав требует вход в аккаунт |
| Senkuro | `api.senkuro.me` | `api.senkuro.com` | источник автоматически пробует оба API |
| Senkognito | `api.senkognito.com`, резерв `api.senkuro.com` | те же адреса | отдельного рабочего `.me` API нет; оба адреса используют `App-Id` Senkognito |
| ReadManga | `a.zazaza.me` | `a.zazaza.me` или `readmanga.me` | `a.zazaza.me` работает по умолчанию; удалённые/скрытые главы могут требовать вход или иметь отказ 404 со стороны сайта |
| InkStory | `inkstory.net` + `api.inuko.me` | те же домены | региональное зеркало не требуется |
| MangaBuff | `mangabuff.ru`, резервные `wss` | `mangabuff.ru` | `wss` извне часто возвращают `403` и работают медленнее |
| Ranobes | `ranobes.com` | тот же домен | сайт включает однократную проверку браузера (`HTTP 429` / `vb_gate`); пройдите проверку в Настройки → Ranobes → «Пройти проверку в WebView» или вставьте Cookies |
| RanobeHub | `ranobehub.org` | тот же домен | региональное зеркало не требуется |
| Ранобэ.рф | `ранобе.рф` (`xn--80acm4afj.xn--p1ai`) | тот же домен | официальное зеркало `ранобе.рф` активно, старый `ранобэ.рф` не резолвится по DNS (доступен в настройках и как fallback) |

Результат может отличаться у конкретного провайдера или VPN. Выбор домена и авторизация находятся в настройках соответствующего источника.

## Разработка

Исходники находятся в `sources/<id>`, общий код — в `templates/`. Пакеты собираются через [aidoku-rs](https://github.com/Aidoku/aidoku-rs).

```bash
rustup target add wasm32-unknown-unknown
cargo install --git https://github.com/Aidoku/aidoku-rs aidoku-cli
cd sources/ru.senkuro
aidoku package
```

Пуш в `main` запускает GitHub Actions, обновляет `.aix`, индекс источников и GitHub Pages.

## Лицензия

MIT. Репозиторий не связан с владельцами сайтов или разработчиками Aidoku.
