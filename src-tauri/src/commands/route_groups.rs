//! 渠道选择的用户侧命令。
//!
//! 路由组就是一个模型名（`route-group:<id>`），随模型选择一起生效；渠道选项随模型
//! 目录接口（`/v1/models`）一并下发，前端不再单独请求路由组或渠道列表。这里只保留
//! 账号级渠道选择的读写。
use serde_json::{json, Value};

use crate::acp::model_gateway::route_selection::{self, RouteSelection};

fn selection_value(selection: RouteSelection) -> Value {
    serde_json::to_value(selection).unwrap_or_else(|_| json!({ "channel": null }))
}

pub fn route_selection_get_core() -> Value {
    selection_value(route_selection::current())
}

pub fn route_selection_set_core(input: RouteSelection) -> Value {
    selection_value(route_selection::update(input.channel))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_get() -> Value {
    route_selection_get_core()
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_set(channel: Option<String>) -> Value {
    route_selection_set_core(RouteSelection { channel })
}
