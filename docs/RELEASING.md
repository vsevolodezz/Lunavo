# Выпуск Lunavo

1. Обновите стабильную версию X.Y.Z на Windows/macOS, в Android и iOS. Увеличьте Android versionCode и iOS CFBundleVersion; идентификаторы приложений и Android-сертификат не меняйте. Слейте проверенный код в main.
2. Аккаунтом владельца откройте Actions → **Prepare complete release draft** → **Run workflow**, выберите main и укажите X.Y.Z и Android versionCode. Пуш тега ничего не публикует. Существующий тег не переиспользуйте.
3. Из одного коммита соберутся Windows x64, macOS arm64 и x64, iOS и Android. На Android отдельное задание, не исполняющее код из репозитория, проверит идентификатор пакета, версию и SHA-256 постоянного сертификата. На iPhone IPA предназначен для самостоятельного подписания.
4. Черновик создаётся только после успешных сборок, проверки шести файлов и расчёта SHA-256. В нём должны быть `Lunavo.apk`, `Lunavo.ipa`, `Lunavo-Setup.exe`, `Lunavo-Portable.zip`, `Lunavo-macOS-arm64.dmg`, `Lunavo-macOS-x64.dmg` и `SHA256SUMS.txt`. Сверьте коммит, заметки и вложения в Releases; нажмите **Publish release** вручную. Не публикуйте частичный черновик, например оставшийся при обрыве загрузки.
5. Если нужен только установщик одной платформы без релиза, запустите соответствующий workflow вручную из main. Android: берите **lunavo-android-signed**, а не промежуточный unsigned APK. Не распространяйте тестовые бинарники из PR.

## Секреты и локальные сборки

Хранятся в Settings → Secrets and variables → Actions. Общие для production-сборок: `LUNAVO_YM_CLIENT_ID`, `LUNAVO_YM_CLIENT_SECRET`, `LUNAVO_YM_CLIENT`, `LUNAVO_YM_SIGN_CLIENT`, `LUNAVO_YM_SIGN_KEY`, `LUNAVO_YM_LYRICS_SIGN_KEY`. Для Android-подписи отдельно: `LUNAVO_ANDROID_RELEASE_KEYSTORE_B64`, `LUNAVO_ANDROID_RELEASE_KEYSTORE_PASSWORD`. Значения, keystore и файлы с ними не включаются в Git, логи и release-архивы исходников. Параметры, используемые на устройстве для работы клиента, тем не менее извлекаемы из скомпилированного приложения; закрытый ключ подписи APK в него не входит.

Локальные production-сборки также требуют шесть переменных окружения. В тестах используйте только инертные фикстуры. При переезде между репозиториями восстановите секреты из доверенной закрытой копии: GitHub не возвращает их значения. Не генерируйте новую подпись ради восстановления CI: Android не примет обновление с другим сертификатом.
