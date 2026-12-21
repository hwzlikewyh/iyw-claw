use super::*;
#[derive(Clone, Default)]
pub(super) struct Item {
    pub id: String,
    pub local_scope: Option<String>,
    pub slug: String,
    pub section: &'static str,
    pub name: String,
    pub(super) sort_name:String,
    pub summary: String,
    pub source: String,
    pub source_name: String,
    pub publisher: String,
    pub category: String,
    pub version: String,
    pub installed: Option<String>,
    pub status: Option<&'static str>,
    pub icon: Option<String>,
    pub search: String,
    pub remote: bool,
    pub namespace: String,
}
fn field<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default().trim()
}
fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}
fn source(row: &Value) -> (&'static str, &'static str) {
    let official = field(row, "publisherType") == "official";
    let organization = match field(row, "audience") {
        "organization" => true,
        "global_market" | "owner_private" => false,
        _ => field(row, "visibility") != "private" && !(official && field(row, "visibility") == "public"),
    };
    if organization {
        ("organization", "组织内部")
    } else if official {
        ("official", "平台提供")
    } else {
        ("user", "开发者发布")
    }
}
fn status(row: &Value, latest: &str, installed: Option<&str>) -> Option<&'static str> {
    match field(&row["currentVersion"], "status") {
        "artifact_pending" => return Some("正在准备安装包"),
        "failed" => return Some("安装包构建失败"),
        _ => {}
    }
    if row["compatibility"] == "incompatible" {
        return Some("当前客户端或平台不兼容");
    }
    match field(row, "installState") {
        "blocked" => Some("当前版本已阻止使用"),
        "preparing" => Some("正在准备"),
        "update_available" => Some("有可用更新"),
        _ => {
            let old = semver::Version::parse(installed?.trim_start_matches('v')).ok()?;
            let next = semver::Version::parse(latest.trim_start_matches('v')).ok()?;
            next.cmp_precedence(&old).is_gt().then_some("有可用更新")
        }
    }
}
pub(super) fn category_label(key: &str) -> &str {
    if let Some(label) = crate::native_language::label("SkillMarketV2", &["categories", key]) {
        return label;
    }
    match key {
        "office-efficiency" => "办公效率",
        "content-creation" => "内容创作",
        "dev-programming" => "开发编程",
        "data-analysis" => "数据分析",
        "design-media" => "设计多媒体",
        "ai-agent" => "AI Agent",
        "knowledge-management" => "知识管理",
        "business-ops" => "商业运营",
        "education" => "教育学习",
        "professional" => "行业专业",
        "it-ops-security" => "IT 运维与安全",
        "life-service" => "生活服务",
        _ => key,
    }
}

impl Item {
    pub(super) fn sort_key(&self) -> (&str, &str, &str, &str) {
        (&self.sort_name,self.section,&self.source,&self.id)
    }
    pub(super) fn skill(row: &Value) -> Option<Self> {
        let id = row["id"].as_str()?.to_owned();
        let name = row["displayName"].as_str()?.to_owned();
        let summary = field(row, "summary").to_owned();
        let slug = field(row, "slug").to_owned();
        let category = field(row, "category").to_owned();
        let (source, label) = source(row);
        let publisher = field(row, "organization_name");
        let publisher = if publisher.is_empty() { field(row, "organizationName") } else { publisher };
        let version = &row["currentVersion"];
        let latest = field(version, "version");
        let installed = row["installedVersion"].as_str().filter(|v| !v.is_empty());
        let tags = strings(&row["tags"]).collect::<Vec<_>>().join(" ");
        let localized = category_label(&category);
        let search = format!("{name} {summary} {category} {localized} {publisher} {tags} {slug}").to_lowercase();
        let plugin = version["packageType"] == "plugin" || row["packageType"] == "plugin";
        Some(Self {
            id,
            local_scope: None,
            sort_name:name.to_lowercase(),
            name,
            summary,
            slug,
            category,
            search,
            section: if plugin { "plugins" } else { "skills" },
            publisher: if publisher.is_empty() { label } else { publisher }.into(),
            source: source.into(),
            source_name: label.into(),
            version: latest.into(),
            installed: installed.map(str::to_owned),
            status: status(row, latest, installed),
            icon: row["iconUrl"].as_str().map(str::to_owned),
            remote: false,
            namespace: String::new(),
        })
    }
    pub(super) fn connector(row: &Value, (provider, label): (&str, &str)) -> Option<Self> {
        let name = row["name"].as_str()?.to_owned();
        let summary = field(row, "description").to_owned();
        let publisher = field(row, "owner");
        let search = format!("{name} {summary} {label}").to_lowercase();
        Some(Self {
            id: row["server_id"].as_str()?.to_owned(),
            local_scope: None,
            sort_name:name.to_lowercase(),
            name,
            summary,
            search,
            section: "connectors",
            source: format!("provider:{provider}"),
            source_name: label.into(),
            publisher: if publisher.is_empty() { label } else { publisher }.into(),
            category: strings(&row["protocols"]).collect::<Vec<_>>().join(" / "),
            version: field(row, "latest_version").into(),
            installed: None,
            slug: String::new(),
            status: None,
            remote: row["remote"] == true,
            namespace: field(row, "namespace").into(),
            icon: row["icon_url"].as_str().map(str::to_owned),
        })
    }
    pub(super) fn route(&self) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("section", self.section);
        if self.section == "connectors" {
            query
                .append_pair("server", &self.id)
                .append_pair("provider", self.source.trim_start_matches("provider:"));
        } else {
            query.append_pair("item", if self.slug.is_empty() { &self.id } else { &self.slug });
        }
        query.finish()
    }
}
impl Market {
    pub(super) fn is_installed(&self, item: &Item) -> bool {
        if item.section == "connectors" {
            self.connector_ids.contains(&item.id)
        } else {
            item.installed.is_some()
        }
    }
}
