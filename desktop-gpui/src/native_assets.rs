use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

// GPUI Kit 的默认资源只含组件子集。补齐应用实际使用的命名图标。
gpui_kit::assets::icon_assets!(
    WorkspaceIcons,
    [
        AppWindow,
        ArrowDown,
        BookOpen,
        Box,
        Brain,
        BriefcaseBusiness,
        Calendar,
        ChartColumn,
        ChartNoAxesCombined,
        ChevronDown,
        ChevronLeft,
        ChevronRight,
        CircleAlert,
        CircleX,
        ClipboardList,
        Clock3,
        Close,
        Copy,
        Copyright,
        Download,
        Ellipsis,
        ExternalLink,
        File,
        FilePenLine,
        FilePlus,
        FileSearch,
        FileText,
        Flame,
        Folder,
        FolderOpen,
        Image,
        Info,
        Link,
        LoaderCircle,
        Megaphone,
        Minus,
        Network,
        Package,
        Palette,
        PanelRight,
        PenLine,
        Plug,
        RefreshCw,
        RotateCcw,
        RotateCw,
        Scan,
        Search,
        Settings,
        ShieldCheck,
        ShoppingCart,
        Sparkles,
        Square,
        SquareTerminal,
        Users,
        Video,
        Wrench,
        X,
        ZoomIn,
        ZoomOut
    ]
);

pub struct WorkspaceAssets;

impl AssetSource for WorkspaceAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match WorkspaceIcons.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(WorkspaceIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
