# Contributing to Micro-Piano / Участие в разработке

Спасибо за интерес к **Micro-Piano**! / Thank you for your interest in **Micro-Piano**!

## Сообщить о баге или предложить идею / Bugs & Ideas

- Используйте вкладку **[Issues](https://github.com/kkkeyOne/Micro-Piano/issues/new/choose)** — там есть готовые формы для багов и предложений.
- Если проблема связана с распознаванием нот или аккордов через микрофон, укажите модель микрофона, инструмент, способ подключения и проходили ли калибровку.

## Pull Requests

1. Сделайте форк репозитория и создайте ветку от `main`.
2. Перед отправкой проверьте сборку и тесты:
   ```powershell
   npm run check
   cargo test --manifest-path src-tauri/Cargo.toml --lib
   ```
3. Откройте Pull Request с коротким описанием изменений.
