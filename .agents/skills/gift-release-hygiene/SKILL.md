---
name: gift-release-hygiene
description: 在 Gift 单一代码库中执行提交、PR、公开发布与归档打包前的卫生检查。凡涉及代码提交、目录整理、许可证合规、发布归档或交付校验时必须加载本技能。
---

# Gift 发布与仓库卫生规范

本技能定义在 Gift 单一代码库中准备提交、PR、公开发布或归档包时的硬性门禁。

## 1. 零本地路径与个人隐私泄露

- 严禁在源码、配置、注释或文档中保留任何盘符路径（`C:\`、`D:\` 等）及宿主机绝对路径前缀（`/mnt/`、`/home/`、`/Users/` 及 local container workspace paths）。
- 仅使用相对于仓库根目录的纯 ASCII 路径。

## 2. 目录分层与正负向测试严格隔离

- 仅在 `examples/` 存放可独立通过校验并运行的 100% 正向示例程序（`basics/`、`workspaces/`、`blueprints/`）。
- 严禁将任何 `reject_*` 或对抗性负向夹具混入 `examples/`；负向夹具统一置于 `tests/ui/fail/`，自举一致性套件置于 `tests/conformance/crucible/`。
- 保持手写规范（`docs/spec/`、`docs/adr/`）与自动生成工程视图（`docs/generated/`）及对外跨语言契约（`contracts/`）物理分离，不遗留已退役的旧目录或单文件巨型静态图谱。

## 3. 洁净 Git 纪律与合规配置

- 采用原子化 Conventional Commits（`feat`/`fix`/`proof`/`docs`/`refactor`/`chore`），确保 `git status` 完全洁净。
- 维护根目录 `.gitattributes`（文本统一 `LF`，自动生成视图标记 `linguist-generated=true`）及 REUSE 3.x（`REUSE.toml` + 纯净 `LICENSES/*.txt`）。

## 4. 可复现打包与诚实校验报告

- 打包前彻底排除 `target/`、`.gift_cache/` 与临时文件。
- 运行 `python3 scripts/check_ssot.py` 与 `bash scripts/verify_all.sh`，如实汇报已执行命令与未执行范围。
