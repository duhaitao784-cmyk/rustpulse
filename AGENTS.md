# RustPulse 提交约定

- 每次提交都要递增 `Cargo.toml` 的版本号并运行 `cargo check` 同步 `Cargo.lock`。版本规则见 [README](README.md#提交与版本)。
- 在同一次提交中将本次改动写入 `CHANGELOG.md` 顶部，使用 `## vX.Y.Z - YYYY-MM-DD` 和具体的中文条目。
- 使用 `vX.Y.Z 简短中文说明` 作为提交标题。提交后核对同名附注标签指向该提交。若本地未启用钩子，手动创建标签。
- 推送时包含相应的附注标签，使用 `git push --follow-tags`。不要覆盖已有版本标签。
