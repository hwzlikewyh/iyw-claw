use std::path::{Path, PathBuf};

use super::{image_error, managed_location, prepare_scope, reject_symlink};
use super::{AcpError, CodexImageScope, ManagedLocation, PreparedScope};

pub(super) fn is_managed_chat_dir(data_dir: &Path, path: &Path) -> bool {
    // Windows 规范路径可能带扩展路径前缀，先统一表示，再按路径组件比较。
    let root = PathBuf::from(super::user_facing_path(data_dir)).join(super::CHAT_SESSIONS_DIR);
    let candidate = PathBuf::from(super::user_facing_path(path));
    let Ok(relative) = candidate.strip_prefix(root) else {
        return false;
    };
    let Ok(parts) = super::normal_components(relative) else {
        return false;
    };
    matches!(parts.as_slice(), [date, id] if super::valid_date(date) && super::valid_uuid(id))
}

pub(crate) async fn validate_path(
    scope: CodexImageScope,
    source: &Path,
) -> Result<PathBuf, AcpError> {
    // 主进程启动时已固定该权威目录；未初始化时拒绝访问工作区外附件。
    let data_dir = std::env::var_os("IYW_CLAW_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| image_error("图片附件存储尚未初始化，请重新连接会话"))?;
    let scope = prepare_scope(&data_dir, scope).await?;
    scoped_path(&scope, source).await
}

pub(crate) async fn recovery_roots(
    data_dir: &Path,
    session: CodexImageScope,
) -> Result<(Vec<PathBuf>, Option<PathBuf>), AcpError> {
    let scope = prepare_scope(data_dir, session).await?;
    let mut roots = Vec::new();
    if let Some(chat) = &scope.chat_dir {
        roots.push(chat.join(super::ATTACHMENTS_DIR));
    }
    let base = scope.data_dir.join(super::CONVERSATION_ATTACHMENTS_DIR);
    roots.extend(
        scope
            .allowed_buckets
            .into_iter()
            .map(|bucket| base.join(bucket)),
    );
    Ok((roots, scope.chat_dir))
}

pub(super) async fn scoped_path(
    scope: &PreparedScope,
    source: &Path,
) -> Result<PathBuf, AcpError> {
    // 先检查收到的路径，再核对解析后的真实位置。
    let root = super::user_facing_path(&scope.data_dir);
    let claimed = super::user_facing_path(source);
    require_scope(scope, managed_location(Path::new(&root), Path::new(&claimed))?)?;
    reject_symlink(source).await?;
    let path = tokio::fs::canonicalize(source)
        .await
        .map_err(|error| super::io_error("image tool attachment", error))?;
    require_scope(scope, managed_location(&scope.data_dir, &path)?)?;
    Ok(path)
}

fn require_scope(scope: &PreparedScope, location: ManagedLocation) -> Result<(), AcpError> {
    if !belongs_to_scope(scope, &location) {
        return Err(image_error(
            "图片附件不属于当前会话，请使用本轮提供的附件路径",
        ));
    }
    Ok(())
}

pub(super) fn belongs_to_scope(scope: &PreparedScope, location: &ManagedLocation) -> bool {
    match location {
        ManagedLocation::Chat(chat_dir) => scope.chat_dir.as_ref() == Some(chat_dir),
        ManagedLocation::Conversation(bucket) => scope.allowed_buckets.contains(bucket),
    }
}
