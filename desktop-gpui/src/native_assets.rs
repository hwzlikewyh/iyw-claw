use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

// GPUI Kit 的默认资源只含组件子集。补齐应用实际使用的命名图标。
gpui_kit::assets::icon_assets!(
    WorkspaceIcons,
    [
        LayoutGrid, LibraryBig, PackageCheck, Coins, Timer, BookOpenText, Cog, Workflow, MessageSquareText, Link2, Focus, Check, SquarePen, Bot, Keyboard,
        Bell, Bubbles, Earth, PanelsTopLeft, Gauge, GripVertical, Save, Pin, PinOff, Shuffle,
        Wifi, Languages, Upload, DatabaseBackup, ImagePlus, ShieldAlert, CalendarDays, Stethoscope,
        Layers, Film, ArrowDownUp, MousePointerClick, ScreenShare, ShieldOff, FileStack, MonitorCog,
        Database, Activity, HeartPulse, ScanEye, WandSparkles, FileDiff, Settings2, List, Code, SkipForward,
        SendHorizontal, Bird, RadioTower, ScanLine, EyeOff,
        MessageCircleQuestionMark, MessageSquare, GitBranch, Share2,
        GitFork, Star, ListChecks, ListTodo, LogOut, Building2, UserRound,
        Columns2, Rows2, CircleArrowUp, Globe, PanelLeft, PanelRightClose,
        Camera, Hand, Bug,
        CalendarClock, Clock, Play, MessageCircle, ArrowRight, ArrowLeft, Plus, Pause,
        CircleDot, CornerUpLeft,
        FileArchive,
        Maximize2, Minimize2,
        AppWindow,
        ArrowUpToLine,
        Gem,
        ArrowDown,
        ArrowUp,
        BookOpen,
        Box,
        Boxes,
        Brain, Cloud, CloudOff, ThumbsUp, ScanSearch, FlaskConical, Tag,
        BriefcaseBusiness,
        Calendar,
        ChartColumn,
        ChartNoAxesCombined,
        ChevronDown,
        ChevronLeft,
        ChevronRight,
        CircleAlert,
        CircleCheck,
        TriangleAlert,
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
        FileCode,
        FileImage,
        FileSpreadsheet,
        Archive,
        Paperclip,
        FilePenLine,
        FilePlus,
        FileSearch,
        FileText,
        Flame,
        Folder,
        FolderOpen,
        FolderSearch,
        PackageOpen,
        Image,
        Info,
        Link,
        LayoutDashboard,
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
        Terminal,
        Users, UsersRound, UserRoundPlus, Hash, Reply, FolderGit2, Waypoints, TextCursorInput, Send, AtSign,
        Video,
        Wrench,
        X,
        ZoomIn,
        ZoomOut,
        Zap,
        MessageSquareMore,
        LayoutDashboard,
        Monitor,
        Sun,
        Moon,
        Eye,
        PencilLine,
        MousePointer2,
        Crop,
        Circle,
        ArrowUpRight,
        Pencil,
        Type,
        Undo2,
        Redo2,
        Trash,
        Eraser,
        SlidersHorizontal,
        MessageSquarePlus
    ]
);

pub struct WorkspaceAssets;

impl AssetSource for WorkspaceAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "fonts/InterVariable.ttf" {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/fonts/InterVariable.ttf"
            ))));
        }
        match WorkspaceIcons.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(WorkspaceIcons.list(path)?);
        if "fonts/InterVariable.ttf".starts_with(path) {
            paths.push("fonts/InterVariable.ttf".into());
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
