# 归档线与提交锚点的处置

2026-11-23对仓库的`archive/*`标签作一次收口。本页只记录每个锚点指向哪次提交、其中哪些信息已经进入main、以及删除后哪些内容不再可解析；它不拥有产品规范，也不把历史树当作可合并分支。

判据两条，按顺序：受控文档是否有硬编码引用；内容相对main**历史**是否有独占。当前树比对不作数——`#898`把测试从`src/**`旁拍平到`tests/unit/`，`#900`改写了30个回退文件，两者都会让旧形态在路径与字节上同时"看起来"是缺口。判定"是否曾在main出现"用的是`git rev-list --objects origin/main`的blob全集，不是`ls-tree origin/main`。

## 保留

### `archive/local-drafts-20261105`

- 指向`161bc44b45b34d6b6a62578579787a85b6b34b54`（2026-11-05），树`936df1928ad5693490967657dbbd298f303fbaa2`。
- 内容：未采纳的作者语言与ripgrep草稿共132项工作区差额。原分支`codex/archive-local-drafts-20261105`已删除，本标签是唯一锚点，也没有对应的PR引用。
- 引用面：`alternatives/本地草稿封存/README.md`的14个blob链接与`docs/运行/验收/作者与组合案例.md`的1个commit链接触达它。
- 独占：187个blob从未在main历史出现，含`LOCAL-DRAFT-ARCHIVE.md`、12份封存Markdown、`docs/产品/*`、`examples/完整工程/*`。
- 重开条件：这些原件被逐项审查并改写进现行正文后，才可按同一清单删除本标签；删除前必须先把15处链接改指到新地址。

### `archive/research-gift-unified-77f4dccc`

- 指向`77f4dcccb586e7b13c72749e1460cfbc02de1540`（2026-11-23），140提交研究线的末端。该线经`#898`以squash落到main的`90bb3f0b`，原历史不能线性重放（`git rebase origin/main`在第123/140提交处出现分支内部冲突）。
- 独占：相对main历史仅1个blob（`package.json`的旧版）。字节层面几乎没有独占内容，保留它是因为squash之后**提交图与提交信息只在这里**。
- 本标签是轻量标签，没有注释；语义以本节为准。远端`refs/pull/898/head`指向同一SHA，但PR引用是平台侧引用，不随clone迁移。
- 重开条件：若这条线的提交历史以任何方式重新进入main，本标签可删。

## 已删除（2026-11-23）

三个标签删除前逐条核对：内容相对main历史没有独占断言，删除后不可解析的只是历史形态。SHA保留在此，在本地对象库尚未回收时可用`git tag <名称> <SHA>`原样恢复。

| 标签 | 指向 | 内容 | 不构成缺口的证据 |
| --- | --- | --- | --- |
| `archive/pr892-author-boundary-fixes-20261019` | `a1628ade7c0ab9fc2302694ee5fdd15433a14219` | 已关闭PR #892的分支末端 | 43个blob未在main历史出现，全部是`docs/作者/*`的2026-10-22版本；这43个文件名在main的`docs/作者/`48份文档中都有后继。远端`refs/pull/892/head`仍指向同一SHA |
| `archive/chore-merge-867-6a2c0044` | `6a2c0044058b73288bc66640c24a88d611fd577c` | 研究线合入去重线时放弃的WIP合并树，从未推送、从未评审 | 551个blob是`#898`拍平前`src/**/*.test.ts`的同址形态；按文件名归一后只剩6条路径不在main，逐条有100%用例标题重合的对应物；第7条`explain-graph-assembly`已由`#901`恢复 |
| `archive/chore-dedupe-867-cdead78b` | `cdead78b47834ea9f8b80c0378a863074f2bb43b` | `#899`推送前的本地提交 | 相对main历史只有2个独占blob：`tests/unit/physical-mutation-lease.test.ts`与`tests/unit/semantic-mutation-staging-workspace.test.ts`的`#900`前形态，与现值分别相差6行与10行 |

`6a2c0044`那6条路径的对应物：`tests/e2e/workspace/override-manifest.test.ts`→`tests/e2e/manifest.test.ts`、`tests/e2e/workspace/reference-pipeline.test.ts`→`tests/e2e/end-to-end.test.ts`、`tests/integration/toolchain/compiler-dependency-fixtures.ts`→`src/adapters/toolchain/dependencies/test/compiler-dependency-fixture.ts`、`tests/unit/compiler/prisma-merge.test.ts`→`tests/unit/prisma-merge-integrity.test.ts`、`tests/unit/core/relative-path-containment.test.ts`→`tests/unit/workspace-containment-hardening.test.ts`、`tests/unit/toolchain/runtime-dependency-binding-admission.test.ts`→`tests/unit/runtime-dependency-binding-integrity.test.ts`。

## 不在这五个锚点内的相邻引用

`alternatives/作者静态前端/设计.md`第142–147行用固定提交`a61bdcd2ede8f8a7ec7c3dd97534c3aa43ebdb23`链接三份中文来源文档。该提交由`refs/pull/867/head`（`0bcf3432`）保活；`#867`已于2026-11-23关闭，PR引用仍在远端。若清理该PR引用，这三条链接会失效。
