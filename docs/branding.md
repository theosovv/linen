# Фирменный стиль Linen

Brand kit находится в [`assets/`](../assets/). Основной знак — **Woven L**: нить образует букву L, а переплетение отсылает к typed signal graph. Эти материалы описывают визуальный язык проекта и не изменяют языковую или runtime-семантику.

![Woven L — основное направление фирменного стиля](../assets/previews/linen-woven-l-final.png)

## Какой файл использовать

| Сценарий | Файлы |
|---|---|
| README, документация, горизонтальная подпись | `svg/linen-horizontal.svg` для светлого фона и `svg/linen-horizontal-dark.svg` для тёмного |
| Вертикальная композиция | `svg/linen-vertical.svg` или `svg/linen-vertical-dark.svg` |
| Самостоятельный знак от 24 px | `svg/woven-l-standard.svg` или `svg/woven-l-standard-dark.svg` |
| Плотный интерфейс и размер 16 px | `svg/woven-l-small.svg` или `svg/woven-l-small-dark.svg` |
| Монохромный знак с фиксированным цветом | `*-mono-ink.svg` для светлого фона, `*-mono-inverse.svg` для тёмного |
| Inline SVG с управлением через CSS | `*-mono.svg`, использующие `currentColor` |
| Browser favicon | `svg/favicon.svg`, `png/favicon.ico` и PNG 16/32/48 px |
| Иконка будущего приложения | `png/app-icon-1024.png` |
| Social preview репозитория | `previews/linen-social-preview-1280x640.png` |
| Аватар отдельной организации | `png/github-avatar-512.png` |

SVG являются исходниками для масштабирования. PNG предназначены для фиксированных размеров и интерфейсов загрузки, которые не принимают SVG. `previews/linen-woven-l-final.png` — презентационный лист brand direction, а не social preview.

Файлы `*-mono.svg` следует встраивать как inline SVG либо использовать в среде, где действительно поддерживается наследование `currentColor`. Внешний CSS страницы не управляет SVG, подключённым через обычный `<img>`; для таких случаев нужны цветные, `mono-ink` или `mono-inverse` варианты.

## Правила использования

- Минимальное свободное пространство вокруг знака — **2u**, где `u` — толщина основной нити.
- Standard symbol используется от 24 px; responsive small symbol — для 16 px и плотных контекстов.
- Нельзя вращать, растягивать, добавлять тени, перерисовывать разрывы или помещать цветной знак на низкоконтрастный фон.
- Переплетение является структурой знака. Не добавляйте тканевый шум или растровую текстуру.
- Файлы без суффикса предназначены для светлого фона, `-dark` — для тёмного.
- Wordmark уже переведён в контуры и не требует установленного шрифта при отображении SVG.

## Цвета

| Token | Light | Dark |
|---|---|---|
| Canvas | `#F4F1E9` | `#101816` |
| Surface | `#FFFEFA` | `#17231F` |
| Text | `#142521` | `#FFFEFA` |
| Muted | `#6E7B74` | `#8FAF9E` |
| Brand | `#176957` | `#83C5A7` |
| Accent | `#C58B45` | `#D3AE79` |

Семантические цвета: `Sig` — `#4B78C2`, modulation — `#8B6BB1`, feedback — `#C58B45`, probe — `#D3AE79`, error — `#C6534C`.

Машиночитаемые значения находятся в [`tokens/linen-tokens.json`](../assets/tokens/linen-tokens.json) и [`tokens/linen-tokens.css`](../assets/tokens/linen-tokens.css). Они являются design tokens, а не конфигурацией компилятора или VM.

## Типографика и graph notation

- UI: **Onest**.
- Code: **JetBrains Mono**.
- Wordmark: **Onest 560**, переведённый в контуры в SVG.

Визуальная notation из tokens: audio — сплошная линия со стрелкой; modulation — сплошная линия с diamond marker; feedback — пунктир с явной задержкой в один sample; probe — точечная линия с oval marker. Эти правила предназначены для будущих explanation/UI слоёв и не объявляют соответствующие продукты реализованными.

## Полный каталог assets

```text
assets/
├── README.txt
├── svg/
│   ├── favicon.svg
│   ├── linen-horizontal.svg
│   ├── linen-horizontal-dark.svg
│   ├── linen-horizontal-mono.svg
│   ├── linen-horizontal-mono-ink.svg
│   ├── linen-horizontal-mono-inverse.svg
│   ├── linen-vertical.svg
│   ├── linen-vertical-dark.svg
│   ├── linen-vertical-mono.svg
│   ├── linen-vertical-mono-ink.svg
│   ├── linen-vertical-mono-inverse.svg
│   ├── woven-l-standard.svg
│   ├── woven-l-standard-dark.svg
│   ├── woven-l-standard-mono.svg
│   ├── woven-l-standard-mono-ink.svg
│   ├── woven-l-standard-mono-inverse.svg
│   ├── woven-l-small.svg
│   ├── woven-l-small-dark.svg
│   ├── woven-l-small-mono.svg
│   ├── woven-l-small-mono-ink.svg
│   └── woven-l-small-mono-inverse.svg
├── png/
│   ├── app-icon-1024.png
│   ├── favicon.ico
│   ├── favicon-16.png
│   ├── favicon-32.png
│   ├── favicon-48.png
│   ├── github-avatar-512.png
│   ├── woven-l-symbol-16.png
│   ├── woven-l-symbol-32.png
│   ├── woven-l-symbol-48.png
│   ├── woven-l-symbol-64.png
│   ├── woven-l-symbol-128.png
│   ├── woven-l-symbol-256.png
│   ├── woven-l-symbol-512.png
│   └── woven-l-symbol-1024.png
├── previews/
│   ├── linen-social-preview-1280x640.png
│   └── linen-woven-l-final.png
└── tokens/
    ├── linen-tokens.json
    └── linen-tokens.css
```

Favicon и app icon уже подготовлены, но не подключены к production: соответствующих web/desktop host surfaces в текущем Core ещё нет. Это готовые ресурсы для отдельных будущих задач, а не разрешение добавлять host или GUI досрочно.

## Настройка GitHub

### README

README использует `linen-horizontal.svg` и `linen-horizontal-dark.svg` через `<picture>` и `prefers-color-scheme`. После commit/push GitHub сам подставит нужный вариант; дополнительная загрузка изображений в issue или wiki не нужна.

### Social preview репозитория

Загрузите [`previews/linen-social-preview-1280x640.png`](../assets/previews/linen-social-preview-1280x640.png) в разделе **Settings → General → Social preview → Edit → Upload an image** репозитория. Файл имеет рекомендованный GitHub размер 1280×640, непрозрачный тёмный фон и размер менее 1 MB.

Добавление PNG в git само по себе не устанавливает social preview. Это отдельная настройка репозитория, описанная в [официальной документации GitHub](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview).

### Аватар

У GitHub нет отдельной аватарки репозитория: рядом с репозиторием показывается изображение владельца — личного аккаунта или организации. Не следует заменять аватар личного аккаунта только ради одного проекта.

Если Linen переедет в отдельную организацию, используйте [`png/github-avatar-512.png`](../assets/png/github-avatar-512.png) в **Organization → Settings → Profile picture → Upload new picture**. Порядок описан в [документации GitHub для организаций](https://docs.github.com/en/organizations/collaborating-with-groups-in-organizations/customizing-your-organizations-profile).

До появления организации основная идентификация репозитория обеспечивается логотипом в README и social preview; отдельные действия с аватаром не требуются.
