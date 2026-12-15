use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "bot_profile")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub name: String,
    pub deleted_name: Option<String>,
    pub description: String,
    pub agent_type: String,
    pub model_id: Option<String>,
    pub avatar: i32,
    pub persona: String,
    pub enabled: bool,
    pub allow_host_read: bool,
    pub allow_host_write: bool,
    pub allow_terminal: bool,
    pub allow_mcp: bool,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
