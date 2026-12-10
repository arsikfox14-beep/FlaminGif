# FlaminGif iOS

Обёртка FlaminGif для iPhone/iPad на Capacitor: тот же веб-интерфейс, что в
Android-версии, локальная сборка GIF, сохранение через системное меню «Поделиться».

Версия: **1.4** (iOS). Bundle ID: `com.video2gif.app`.

## Сборка IPA

IPA собирается в GitHub Actions на macOS (`.github/workflows/ios.yml`).
Готовая сборка — **unsigned IPA**: подписать её можно через AltStore, Sideloadly
или Xcode.

Локально на macOS:

```bash
npm ci
npx cap sync ios
cd ios/App
xcodebuild -workspace App.xcworkspace -scheme App -configuration Release \
  -sdk iphoneos CODE_SIGNING_ALLOWED=NO
```

Затем собрать `Payload/App.app` в zip и переименовать в `.ipa`.

## Что внутри

- `www/` — веб-приложение (конвертация видео/картинок в GIF);
- `ios/` — Xcode-проект Capacitor;
- `@capacitor/filesystem` и `@capacitor/share` — сохранение готового GIF.
