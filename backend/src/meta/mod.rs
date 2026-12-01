//! `meta` 模块：元数据层（数据库、仓储、正文引用解析）。
pub mod db;
pub mod inline;
pub mod repo;

pub use db::Db;
