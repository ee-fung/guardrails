# 护栏

把文档排版、约定式提交和仓库卫生规则装进Git仓库。提交前hook运行全部检查，提交信息hook校验标题。

## 安装

```bash
./install.sh /path/to/your-repo
```

[install.sh](install.sh)复制[AGENTS.md](AGENTS.md)、通用的提交与文档检查及[.githooks](.githooks)，写入[.markdownlint.json](.markdownlint.json)，已有则跳过。它设置`core.hooksPath`，把安装的文件登记到`.git/info/exclude`并从Git索引移除，然后运行全部检查。安装的文件只在本地生效，不随仓库提交或推送。默认不覆盖目标仓库的已有文件内容。`--force`覆盖模板管理的文件。安装器自测与模板仓库自身的卫生规则不会复制到目标仓库。卫生规则只约束模板自身，忽略规则由各仓库自己定。

检查失败会返回非零状态，但已复制的文件和hook配置会保留。

## 用法

下游清单不随仓库提交，[.gitignore](.gitignore)忽略它，克隆后要自己建一份。每行一个仓库路径，`#`开头的是注释，相对路径按本仓库根目录解析。

```bash
printf '%s\n' ../my-repo /srv/other-repo >downstreams.txt
bash sync.sh
```

[sync.sh](sync.sh)对清单里的每个仓库跑一遍`install.sh --force`，覆盖模板管理的文件，使下游[AGENTS.md](AGENTS.md)与模板一致。它逐个输出ok、FAIL或skip，最后汇总成功、失败与跳过数，有失败时退出码非零。目录不存在的条目只算跳过。

清单也可以放在别处：`bash sync.sh /path/to/list.txt`。

## 目录结构

[checks/run.sh](checks/run.sh)依次运行每个`checks/<area>/run.sh`，汇总其`# summary pass=N fail=N`行。缺少汇总行也算失败。

| 路径 | 说明 |
| --- | --- |
| [checks/commit](checks/commit) | 校验提交标题，拒绝正文，测试commit-msg hook |
| [checks/changelog](checks/changelog) | 存在CHANGELOG.md时校验Keep a Changelog结构与SemVer顺序 |
| [checks/docs](checks/docs) | 运行markdownlint与[checks/docs/lint.py](checks/docs/lint.py) |
| [checks/hygiene](checks/hygiene) | 仅检查模板仓库，拒绝已跟踪的冗余文档、日志、产物、临时文件与非产品工具 |
| [checks/install](checks/install) | 在临时Git仓库中测试安装器，不复制到目标仓库 |
| [checks/release](checks/release) | 校验本地发布标签的SemVer格式及对应提交标题 |

[.githooks/pre-commit](.githooks/pre-commit)调用总入口。[.githooks/commit-msg](.githooks/commit-msg)调用[checks/commit/validate.sh](checks/commit/validate.sh)。文档规则与自检放在[checks/docs](checks/docs)，提交规则的解析与测试放在[checks/commit](checks/commit)。

## 验证

```bash
bash checks/run.sh
```

文档检查需要全局安装markdownlint-cli2。

新增检查时创建`checks/<area>/run.sh`，输出规定格式的汇总行，并以失败数决定退出状态。总入口与提交前hook会自动发现它。

[checks/hygiene/run.sh](checks/hygiene/run.sh)检查Git索引，因此会拒绝进入暂存区的冗余文档、日志、产物、临时文件与非产品工具。

## 许可

MIT，见[LICENSE](LICENSE)。
