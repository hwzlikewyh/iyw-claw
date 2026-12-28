//! 路由组 / 渠道选择的用户侧命令。
//!
//! 路由组与渠道选项随模型目录接口（`/v1/models`）一并下发，前端不再单独请求
//! 路由组或渠道列表；这里只保留账号级选择的读写。
use serde::Deserialize;
use serde_json::{json, Value};

use crate::acp::model_gateway::route_selection::{self, RouteSelection};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSelectionInput {
    #[serde(default)]
    pub route_group: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

fn selection_value(selection: RouteSelection) -> Value {
    serde_json::to_value(selection).unwrap_or_else(|_| json!({ "routeGroup": null, "channel": null }))
}

pub fn route_selection_get_core() -> Value {
    selection_value(route_selection::current())
}

pub fn route_selection_set_core(input: RouteSelectionInput) -> Value {
    selection_value(route_selection::update(input.route_group, input.channel))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_get() -> Value {
    route_selection_get_core()
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_set(
    route_group: Option<String>,
    channel: Option<String>,
) -> Value {
    route_selection_set_core(RouteSelectionInput {
        route_group,
        channel,
    })
}
