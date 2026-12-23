// 实体和迁移保持原文件位置，迁移名、顺序、SQL 和模块相对路径均不变。
#[path = "../src/db/entities/mod.rs"]
pub mod entities;
#[path = "../src/db/migration/mod.rs"]
pub mod migration;
