use std::path::{Path, PathBuf};

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ConnectionTrait, EntityTrait, IntoActiveModel, Set,
};

use crate::db::entities::bot_group::{member, profile};
use crate::db::entities::folder::{self, FolderKind};
use crate::db::error::DbError;
use crate::db::service::folder_service::DEFAULT_FOLDER_COLOR;

use super::super::access::MemberAccess;

// 在创建消息的事务内仅保留目录身份。Git 检出放在抢占步骤之后，避免长时间占用 SQLite 写锁。
pub(super) async fn reserve<C: ConnectionTrait>(
    conn: &C,
    membership: member::Model,
    source: (&folder::Model, &profile::Model),
) -> Result<folder::Model, DbError> {
    let (root, bot) = source;
    if let Some(id) = membership.workspace_folder_id {
        let workspace = folder::Entity::find_by_id(id)
            .one(conn)
            .await?
            .ok_or_else(|| DbError::NotFound("Bot workspace".into()))?;
        check_binding(root, &workspace)?;
        return Ok(workspace);
    }

    let workspace = new_workspace(root, bot, membership.group_id)?
        .insert(conn)
        .await?;
    let mut active = membership.into_active_model();
    active.workspace_folder_id = Set(Some(workspace.id));
    active.update(conn).await?;
    tracing::info!(
        bot_id = bot.id,
        folder_id = workspace.id,
        git = workspace.git_branch.is_some(),
        "[bot-groups] Reserved member workspace"
    );
    Ok(workspace)
}

fn new_workspace(
    root: &folder::Model,
    bot: &profile::Model,
    group_id: i32,
) -> Result<folder::ActiveModel, DbError> {
    let root_path = Path::new(&root.path);
    if !root_path.is_absolute() || !root_path.is_dir() {
        return Err(DbError::Validation(
            "Bot group folder is unavailable".into(),
        ));
    }
    // 重新入群或使用另一套数据库时，即使整数 ID 相同也要分配新目录。
    let key = format!("g{group_id}-b{}-{}", bot.id, uuid::Uuid::new_v4().simple());
    let is_git = root.kind == FolderKind::Regular && root_path.join(".git").try_exists()?;
    let path = workspace_path(root_path, &key, is_git)?;
    let now = Utc::now();
    Ok(folder::ActiveModel {
        id: NotSet,
        name: Set(format!("{} · {}", root.name, bot.name)),
        path: Set(path
            .into_os_string()
            .into_string()
            .map_err(|_| DbError::Validation("Invalid Bot workspace path".into()))?),
        git_branch: Set(is_git.then(|| format!("iyw/bot-{key}"))),
        default_agent_type: Set(Some(bot.agent_type.clone())),
        last_opened_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
        is_open: Set(false),
        sort_order: Set(root.sort_order),
        color: Set(DEFAULT_FOLDER_COLOR.into()),
        parent_id: Set(Some(root.id)),
        kind: Set(FolderKind::BotGroup),
    })
}

fn workspace_path(root: &Path, key: &str, git: bool) -> Result<PathBuf, DbError> {
    if !git {
        return Ok(crate::paths::iyw_claw_user_dir()
            .join("bot-workspaces")
            .join(key));
    }
    let parent = root.parent().ok_or_else(|| {
        DbError::Validation("Choose a Git repository with a writable parent folder".into())
    })?;
    Ok(parent.join(format!("iyw-bot-{key}")))
}

pub(crate) fn check_binding(
    root: &folder::Model,
    workspace: &folder::Model,
) -> Result<(), DbError> {
    if root.deleted_at.is_some()
        || !matches!(root.kind, FolderKind::Regular | FolderKind::Chat)
        || workspace.kind != FolderKind::BotGroup
        || workspace.parent_id != Some(root.id)
        || workspace.deleted_at.is_some()
    {
        return Err(DbError::Validation(
            "Bot workspace binding is unavailable".into(),
        ));
    }
    Ok(())
}

pub(crate) async fn prepare(access: &MemberAccess) -> Result<(), DbError> {
    let root = Path::new(&access.root.path);
    let path = Path::new(&access.workspace.path);
    if !root.is_dir() || !path.is_absolute() {
        return Err(DbError::Validation(
            "Bot workspace root is unavailable".into(),
        ));
    }
    if !path.try_exists()? {
        match &access.workspace.git_branch {
            Some(branch) => add_worktree(root, path, branch).await?,
            None => tokio::fs::create_dir_all(path).await?,
        }
        tracing::info!(
            bot_id = access.bot.id,
            folder_id = access.workspace.id,
            "[bot-groups] Member workspace prepared"
        );
    }
    validate(access).await
}

pub(crate) async fn validate(access: &MemberAccess) -> Result<(), DbError> {
    let root = Path::new(&access.root.path);
    let path = Path::new(&access.workspace.path);
    let canonical = tokio::fs::canonicalize(path).await?;
    let source = tokio::fs::canonicalize(root).await?;
    if !path.is_dir() || canonical == source || path.symlink_metadata()?.is_symlink() {
        return Err(DbError::Validation(
            "Bot workspace is not independent".into(),
        ));
    }
    if let Some(branch) = &access.workspace.git_branch {
        if !crate::git_repo::is_git_repo(root) || !path.join(".git").is_file() {
            return Err(DbError::Validation("Bot worktree is unavailable".into()));
        }
        verify_worktree(root, &canonical, branch).await?;
    } else {
        let parent = crate::paths::iyw_claw_user_dir().join("bot-workspaces");
        if canonical.parent() != Some(tokio::fs::canonicalize(parent).await?.as_path()) {
            return Err(DbError::Validation(
                "Bot folder is outside its workspace".into(),
            ));
        }
    }
    Ok(())
}

async fn add_worktree(root: &Path, path: &Path, branch: &str) -> Result<(), DbError> {
    if !crate::git_repo::is_git_repo(root) || !branch.starts_with("iyw/bot-") {
        return Err(DbError::Validation(
            "Invalid Bot repository or branch".into(),
        ));
    }
    let reference = format!("refs/heads/{branch}");
    let status = crate::process::tokio_command("git")
        .current_dir(root)
        .args(["show-ref", "--verify", "--quiet", &reference])
        .status()
        .await?;
    if status.code() == Some(1) {
        return crate::commands::folders::git_worktree_add(
            root.to_string_lossy().into_owned(),
            branch.to_owned(),
            path.to_string_lossy().into_owned(),
        )
        .await
        .map_err(|error| DbError::Validation(error.detail.unwrap_or(error.message)));
    }
    if !status.success() {
        return Err(DbError::Validation(
            "Cannot read Bot repository refs".into(),
        ));
    }
    let output = crate::process::tokio_command("git")
        .current_dir(root)
        .args(["worktree", "add", "--"])
        .arg(path)
        .arg(branch)
        .output()
        .await?;
    if !output.status.success() {
        tracing::warn!(exit = ?output.status.code(), "[bot-groups] Failed to reattach member worktree");
        return Err(DbError::Validation(
            "Could not reattach the Bot branch. Check its worktree in Git.".into(),
        ));
    }
    Ok(())
}

async fn verify_worktree(root: &Path, path: &Path, branch: &str) -> Result<(), DbError> {
    let output = crate::process::tokio_command("git")
        .current_dir(root)
        .args(["worktree", "list", "--porcelain", "-z"])
        .output()
        .await?;
    if !output.status.success() {
        return Err(DbError::Validation(
            "Cannot read registered worktrees".into(),
        ));
    }
    let expected = format!("branch refs/heads/{branch}");
    let mut candidate = None;
    for field in output.stdout.split(|byte| *byte == 0) {
        if let Some(value) = field.strip_prefix(b"worktree ") {
            candidate = std::str::from_utf8(value).ok();
        } else if field == expected.as_bytes() {
            let dir =
                candidate.ok_or_else(|| DbError::Validation("Invalid Bot worktree path".into()))?;
            if tokio::fs::canonicalize(dir).await? == path {
                return Ok(());
            }
        }
    }
    Err(DbError::Validation(
        "Bot workspace does not match its registered Git branch".into(),
    ))
}
