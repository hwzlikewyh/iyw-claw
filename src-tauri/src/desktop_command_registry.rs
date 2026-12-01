// 每条命令由 Tauri 原生宏生成独立处理器，缩小单个函数的编译与栈空间。
macro_rules! command_name {
    ($command:ident) => {
        stringify!($command)
    };
    ($head:ident :: $($tail:ident)::+) => {
        $crate::desktop_command_registry::command_name!($($tail)::+)
    };
}

macro_rules! command_handlers {
    ($($($path:ident)::+),* $(,)?) => {{
        type Handler = fn(tauri::ipc::Invoke<tauri::Wry>) -> bool;
        let entries: &[(&str, Handler)] = &[
            $({
                fn handle(invoke: tauri::ipc::Invoke<tauri::Wry>) -> bool {
                    // 为原生宏的闭包提供参数类型，逐条注册时不依赖外层 Builder 推断。
                    let handler: Handler = tauri::generate_handler![$($path)::+];
                    handler(invoke)
                }
                ($crate::desktop_command_registry::command_name!($($path)::+), handle)
            }),*
        ];
        let mut handlers = std::collections::HashMap::with_capacity(entries.len());
        for &(name, handler) in entries {
            // 与原生 match 一样，重复命令名时采用首次注册的处理器。
            handlers.entry(name).or_insert(handler);
        }
        move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            match handlers.get(invoke.message.command()) {
                Some(handler) => handler(invoke),
                None => false,
            }
        }
    }};
}

pub(crate) use command_handlers;
pub(crate) use command_name;
