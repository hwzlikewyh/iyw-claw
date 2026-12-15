use sea_orm_migration::prelude::*;

mod m20260211_000001_init;
mod m20260219_000001_folder_command;
mod m20260221_000001_folder_is_open;
mod m20260226_000001_agent_setting;
mod m20260227_000001_folder_parent_branch;
mod m20260330_000001_chat_channel;
mod m20260401_000001_chat_channel_sender_context;
mod m20260404_000001_model_provider;
mod m20260406_000001_agent_setting_model_provider;
mod m20260420_000001_opened_tabs;
mod m20260422_000001_folder_sort_order;
mod m20260423_000001_drop_folder_parent_branch;
mod m20260424_000001_folder_color;
mod m20260424_000002_quick_message;
mod m20260513_000001_remote_workspace_connection;
mod m20260518_000001_model_provider_single_type_and_model;
mod m20260522_000001_delegation_columns;
mod m20260607_000001_folder_parent_id;
mod m20260608_000001_conversation_title_locked;
mod m20260610_000001_conversation_pinned_at;
mod m20260611_000001_folder_is_chat;
mod m20260612_000001_conversation_folder_kind;
mod m20260621_000001_automation;
mod m20260630_000001_conversation_parent_id_index;
mod m20260703_000001_chat_channel_thread_binding;
mod m20260721_000001_chat_channel_drop_telegram;
mod m20260729_000001_agent_version_center;
mod m20260801_000001_chat_channel_reliability;
mod m20260805_000001_task_artifact;
mod m20260807_000001_agent_input_outbox;
mod m20260811_000001_task_artifact_kind;
mod m20260811_000002_plugin_installation;
mod m20260812_000001_agent_input_ordering;
mod m20260812_000003_chat_channel_agent_tools;
mod m20260814_000001_skill_activation_policy;
mod m20260816_000001_chat_channel_sender_context_weixin_context;
mod m20260816_000002_memory_recall_index;
mod m20260817_000001_memory_recall_temporal_index;
mod m20260817_000002_capability_preference;
mod m20260820_000001_chat_channel_conversation_binding;
mod m20260822_000001_conversation_title_source;
mod m20260825_000001_current_reply_artifact_generation;
mod m20260826_000001_plugin_runtime_state;
mod m20260829_000001_memory_learning;
mod m20260904_000001_task_artifact_message;
mod m20260919_000001_crud_indexes;
mod m20260919_000002_memory_authority;
mod m20260920_000001_memory_lifecycle;
mod m20260920_000002_conversation_session_segment;
mod m20260921_000001_chat_channel_outbox;
mod m20261014_000001_intelligent_ui;
mod m20261016_000001_automation_delivery;
mod m20261022_000001_chat_channel_delivery_states;
mod m20261211_000001_bot_groups;
mod m20261213_000001_bot_group_workspaces;
mod m20261213_000002_bot_group_requests;
mod m20261213_000003_conversation_bots;
mod m20261214_000001_bot_preferences;
mod m20261214_000002_automation_bot_target;
mod m20261215_000001_bot_history;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260211_000001_init::Migration),
            Box::new(m20260219_000001_folder_command::Migration),
            Box::new(m20260221_000001_folder_is_open::Migration),
            Box::new(m20260226_000001_agent_setting::Migration),
            Box::new(m20260227_000001_folder_parent_branch::Migration),
            Box::new(m20260330_000001_chat_channel::Migration),
            Box::new(m20260401_000001_chat_channel_sender_context::Migration),
            Box::new(m20260404_000001_model_provider::Migration),
            Box::new(m20260406_000001_agent_setting_model_provider::Migration),
            Box::new(m20260420_000001_opened_tabs::Migration),
            Box::new(m20260422_000001_folder_sort_order::Migration),
            Box::new(m20260423_000001_drop_folder_parent_branch::Migration),
            Box::new(m20260424_000001_folder_color::Migration),
            Box::new(m20260424_000002_quick_message::Migration),
            Box::new(m20260513_000001_remote_workspace_connection::Migration),
            Box::new(m20260518_000001_model_provider_single_type_and_model::Migration),
            Box::new(m20260522_000001_delegation_columns::Migration),
            Box::new(m20260607_000001_folder_parent_id::Migration),
            Box::new(m20260608_000001_conversation_title_locked::Migration),
            Box::new(m20260610_000001_conversation_pinned_at::Migration),
            Box::new(m20260611_000001_folder_is_chat::Migration),
            Box::new(m20260612_000001_conversation_folder_kind::Migration),
            Box::new(m20260621_000001_automation::Migration),
            Box::new(m20260630_000001_conversation_parent_id_index::Migration),
            Box::new(m20260703_000001_chat_channel_thread_binding::Migration),
            Box::new(m20260721_000001_chat_channel_drop_telegram::Migration),
            Box::new(m20260729_000001_agent_version_center::Migration),
            Box::new(m20260801_000001_chat_channel_reliability::Migration),
            Box::new(m20260805_000001_task_artifact::Migration),
            Box::new(m20260807_000001_agent_input_outbox::Migration),
            Box::new(m20260811_000001_task_artifact_kind::Migration),
            Box::new(m20260811_000002_plugin_installation::Migration),
            Box::new(m20260812_000001_agent_input_ordering::Migration),
            Box::new(m20260812_000003_chat_channel_agent_tools::Migration),
            Box::new(m20260814_000001_skill_activation_policy::Migration),
            Box::new(m20260816_000001_chat_channel_sender_context_weixin_context::Migration),
            Box::new(m20260816_000002_memory_recall_index::Migration),
            Box::new(m20260817_000001_memory_recall_temporal_index::Migration),
            Box::new(m20260817_000002_capability_preference::Migration),
            Box::new(m20260820_000001_chat_channel_conversation_binding::Migration),
            Box::new(m20260822_000001_conversation_title_source::Migration),
            Box::new(m20260825_000001_current_reply_artifact_generation::Migration),
            Box::new(m20260826_000001_plugin_runtime_state::Migration),
            Box::new(m20260829_000001_memory_learning::Migration),
            Box::new(m20260904_000001_task_artifact_message::Migration),
            Box::new(m20260919_000001_crud_indexes::Migration),
            Box::new(m20260919_000002_memory_authority::Migration),
            Box::new(m20260920_000001_memory_lifecycle::Migration),
            Box::new(m20260920_000002_conversation_session_segment::Migration),
            Box::new(m20260921_000001_chat_channel_outbox::Migration),
            Box::new(m20261014_000001_intelligent_ui::Migration),
            Box::new(m20261016_000001_automation_delivery::Migration),
            Box::new(m20261022_000001_chat_channel_delivery_states::Migration),
            Box::new(m20261211_000001_bot_groups::Migration),
            Box::new(m20261213_000001_bot_group_workspaces::Migration),
            Box::new(m20261213_000002_bot_group_requests::Migration),
            Box::new(m20261213_000003_conversation_bots::Migration),
            Box::new(m20261214_000001_bot_preferences::Migration),
            Box::new(m20261214_000002_automation_bot_target::Migration),
            Box::new(m20261215_000001_bot_history::Migration),
        ]
    }
}
