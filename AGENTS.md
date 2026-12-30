# AGENTS

- 所有仓库的提交标题遵循[Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/)
- 破坏性变更在类型或范围后添加`!`，不要使用`BREAKING CHANGE`脚注
- 存在`CHANGELOG.md`时遵循[Keep a Changelog](https://keepachangelog.com/en/1.1.0/)的结构
- 未发布Releases的仓库不要创建`CHANGELOG.md`
- 只有`feat`、`fix`和`chore(release)`类型的提交可以写入或修改`CHANGELOG.md`
- 写入`Unreleased`时，分类只使用`Added`、`Changed`、`Deprecated`、`Removed`、`Fixed`和`Security`
- 发布说明正文使用中文，分类标题保留规范英文
- `Unreleased`位于所有版本之前，最新发布版本排在最前
- 仅在用户明确要求发布时整理发布版本，创建标签或发布前再次确认
- 发布前检查上一版本以来的变更，新建`[X.Y.Z] - YYYY-MM-DD`章节并保留`Unreleased`
- 发布提交标题使用`chore(release): x.y.z`，对应Git标签指向该提交
- 版本号遵循[SemVer](https://semver.org/)，Git标签使用`vX.Y.Z`
- 初始开发版本从`0.1.0`开始
- `0.x`阶段的破坏性变更与`feat`递增次版本，`fix`递增修订版本
- 从`1.0.0`开始，破坏性变更递增主版本，`feat`递增次版本，`fix`递增修订版本
