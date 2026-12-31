# Installer Payload

Положите сюда `rust-suite-payload.zip` (архив с собранными `.exe` и `RustRemote.apk`) или запустите:

```powershell
powershell -ExecutionPolicy Bypass -File ../../scripts/build-installer.ps1
```

Бинарный архив намеренно исключён из Git (`.gitignore`). Готовый установщик публикуется в **GitHub Releases**.
