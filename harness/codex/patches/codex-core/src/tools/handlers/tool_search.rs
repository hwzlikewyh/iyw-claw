use crate::function_tool::FunctionCallError;
use crate::tools::code_mode::code_mode_schema_options;
use crate::tools::code_mode::prepare_code_mode_tool_definitions;
use crate::tools::context::ToolCallSource;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::context::ToolSearchOutput;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::tool_search_spec::ToolSearchSourceListing;
use crate::tools::handlers::tool_search_spec::create_tool_search_tool;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;
use crate::tools::registry::ToolExposure;
use crate::tools::registry::ToolRegistry;
use crate::tools::router::ToolRouter;
use crate::tools::spec_plan::is_hidden_by_code_mode_only;
use bm25::Embedder;
use bm25::EmbedderBuilder;
use bm25::Language;
use bm25::Scorer;
use codex_prompts::ResolvedModelMessages;
use codex_tools::CodeModeSchemaOptions;
use codex_tools::IndirectNamespacePrefixes;
use codex_tools::JsonToolOutput;
use codex_tools::LoadableToolSpec;
use codex_tools::TOOL_SEARCH_DEFAULT_LIMIT;
use codex_tools::TOOL_SEARCH_TOOL_NAME;
use codex_tools::ToolName;
use codex_tools::ToolSearchEntry;
use codex_tools::ToolSearchInfo;
use codex_tools::ToolSpec;
use codex_tools::coalesce_loadable_tool_specs;
use serde::Serialize;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::Weak;
use tokio::sync::watch;
use tracing::instrument;

#[derive(Serialize)]
struct CodeModeSearchResult {
    name: String,
    description: String,
}

pub struct ToolSearchHandler {
    search_infos: Arc<Vec<ToolSearchInfo>>,
    source_listing: ToolSearchSourceListing,
    spec: ToolSpec,
    index: OnceLock<watch::Receiver<Option<Arc<ToolSearchIndex>>>>,
}

struct ToolSearchIndex {
    embedder: Embedder,
    scorer: Scorer<usize>,
}

#[derive(Default)]
pub(crate) struct ToolSearchHandlerCache {
    cached: Mutex<Option<CachedToolSearchHandler>>,
}

struct CachedToolSearchHandler {
    handler: Arc<ToolSearchHandler>,
    sources: Vec<ToolSearchSource>,
}

enum ToolSearchSource {
    Immutable(Weak<dyn CoreToolRuntime>),
    Dynamic(Box<ToolSearchInfo>),
}

impl ToolSearchHandlerCache {
    #[instrument(level = "trace", skip_all)]
    pub(crate) fn get_or_build(
        &self,
        registry: &ToolRegistry,
        source_listing: ToolSearchSourceListing,
    ) -> Arc<ToolSearchHandler> {
        let sources = registry
            .entries()
            .filter(|tool| tool.exposure.is_deferred())
            .filter_map(|tool| {
                if let Some(runtime) = tool.cached_runtime() {
                    Some(ToolSearchSource::Immutable(Arc::downgrade(runtime)))
                } else {
                    registry
                        .search_info(tool)
                        .map(Box::new)
                        .map(ToolSearchSource::Dynamic)
                }
            })
            .collect::<Vec<_>>();

        {
            let cached = self.cached();
            if let Some(cached) = cached.as_ref()
                && cached.handler.source_listing == source_listing
                && Self::sources_match(&cached.sources, &sources)
            {
                return Arc::clone(&cached.handler);
            }
        }

        let search_infos = sources
            .iter()
            .filter_map(|source| match source {
                ToolSearchSource::Immutable(runtime) => {
                    runtime.upgrade().and_then(|runtime| runtime.search_info())
                }
                ToolSearchSource::Dynamic(search_info) => Some(search_info.as_ref().clone()),
            })
            .collect();

        let handler = Arc::new(ToolSearchHandler::new(search_infos, source_listing));
        let mut cached = self.cached();
        if let Some(cached) = cached.as_ref()
            && cached.handler.source_listing == source_listing
            && Self::sources_match(&cached.sources, &sources)
        {
            return Arc::clone(&cached.handler);
        }
        *cached = Some(CachedToolSearchHandler {
            handler: Arc::clone(&handler),
            sources,
        });
        handler
    }

    fn sources_match(cached_sources: &[ToolSearchSource], sources: &[ToolSearchSource]) -> bool {
        cached_sources.len() == sources.len()
            && cached_sources
                .iter()
                .zip(sources)
                .all(|(cached, current)| match (cached, current) {
                    (ToolSearchSource::Immutable(cached), ToolSearchSource::Immutable(current)) => {
                        Weak::ptr_eq(cached, current)
                    }
                    (ToolSearchSource::Dynamic(cached), ToolSearchSource::Dynamic(current)) => {
                        cached == current
                    }
                    (ToolSearchSource::Immutable(_), ToolSearchSource::Dynamic(_))
                    | (ToolSearchSource::Dynamic(_), ToolSearchSource::Immutable(_)) => false,
                })
    }

    fn cached(&self) -> std::sync::MutexGuard<'_, Option<CachedToolSearchHandler>> {
        match self.cached.lock() {
            Ok(cached) => cached,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl ToolSearchHandler {
    #[instrument(
        level = "trace",
        skip_all,
        fields(search_info_count = search_infos.len())
    )]
    pub(crate) fn new(
        search_infos: Vec<ToolSearchInfo>,
        source_listing: ToolSearchSourceListing,
    ) -> Self {
        let search_source_infos = search_infos
            .iter()
            .filter_map(|search_info| search_info.source_info.clone())
            .collect::<Vec<_>>();
        let spec = create_tool_search_tool(
            &search_source_infos,
            TOOL_SEARCH_DEFAULT_LIMIT,
            source_listing,
        );
        Self {
            search_infos: Arc::new(search_infos),
            source_listing,
            spec,
            index: OnceLock::new(),
        }
    }
}

impl ToolSearchIndex {
    #[instrument(
        name = "tool_search.build_index",
        level = "trace",
        skip_all,
        fields(search_info_count = search_infos.len())
    )]
    fn new(search_infos: &[ToolSearchInfo]) -> Self {
        let corpus = search_infos
            .iter()
            .map(|search_info| search_info.entry.search_text.as_str())
            .collect::<Vec<_>>();
        let embedder = EmbedderBuilder::with_fit_to_corpus(Language::English, &corpus).build();
        let mut scorer = Scorer::new();
        for (id, text) in corpus.into_iter().enumerate() {
            scorer.upsert(&id, embedder.embed(text));
        }
        Self { embedder, scorer }
    }
}

impl ToolExecutor<ToolInvocation> for ToolSearchHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(TOOL_SEARCH_TOOL_NAME)
    }

    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl ToolSearchHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn crate::tools::context::ToolOutput>, FunctionCallError> {
        let ToolInvocation {
            payload,
            source,
            step_context,
            ..
        } = invocation;
        let nested = matches!(source, ToolCallSource::CodeMode { .. });

        let args = match payload {
            ToolPayload::ToolSearch { arguments } => arguments,
            ToolPayload::Function { arguments } if nested => super::parse_arguments(&arguments)?,
            _ => {
                return Err(FunctionCallError::Fatal(format!(
                    "{TOOL_SEARCH_TOOL_NAME} handler received unsupported payload"
                )));
            }
        };

        let query = args.query.trim();
        if query.is_empty() {
            return Err(FunctionCallError::RespondToModel(
                "query must not be empty".to_string(),
            ));
        }
        let limit = args.limit.unwrap_or(TOOL_SEARCH_DEFAULT_LIMIT);

        if limit == 0 {
            return Err(FunctionCallError::RespondToModel(
                "limit must be greater than zero".to_string(),
            ));
        }

        let model_messages = ResolvedModelMessages::from_model(&step_context.settings.model_info);
        let indirect_prefixes = step_context
            .tool_router
            .indirect_namespace_prefixes(model_messages.indirect_description_prefixes())
            .map_err(|error| FunctionCallError::Fatal(error.to_string()))?;

        if nested {
            let tools = self
                .search_code_mode(
                    query,
                    limit,
                    &step_context.tool_router,
                    code_mode_schema_options(&step_context.turn.config),
                    &indirect_prefixes,
                )
                .await?;
            return Ok(boxed_tool_output(JsonToolOutput::new(serde_json::json!({
                "tools": tools,
            }))));
        }

        let router = &step_context.tool_router;
        let search_name = self.tool_name();
        let model_only = router.registered_tool(&search_name).is_some_and(|tool| {
            is_hidden_by_code_mode_only(router.tool_mode(), &search_name, tool.exposure)
        }) && router
            .model_visible_specs()
            .iter()
            .any(|spec| matches!(spec, ToolSpec::ToolSearch { .. }));
        let mut tools = self
            .search(query, limit, |entry| {
                // In Code Mode-only sessions, top-level search can be kept for model-only tools.
                !model_only
                    || entry.tool_names().all(|name| {
                        router
                            .registered_tool(&name)
                            .is_some_and(|tool| tool.exposure == ToolExposure::DeferredModelOnly)
                    })
            })
            .await?;
        indirect_prefixes.apply_search(&mut tools);

        Ok(boxed_tool_output(ToolSearchOutput { tools }))
    }
}

impl CoreToolRuntime for ToolSearchHandler {}

impl ToolSearchHandler {
    async fn search_code_mode(
        &self,
        query: &str,
        limit: usize,
        router: &ToolRouter,
        schema_options: CodeModeSchemaOptions,
        indirect_prefixes: &IndirectNamespacePrefixes<'_>,
    ) -> Result<Vec<CodeModeSearchResult>, FunctionCallError> {
        let mut tools = Vec::new();
        // Apply the exact step's nested-tool policy before limiting ranked results.
        for entry in self.search_entries(query).await? {
            for candidate_name in entry.tool_names() {
                let candidate_name = candidate_name.with_default_namespace();
                let name = codex_code_mode::normalize_code_mode_identifier(
                    &codex_tools::code_mode_name_for_tool_name(&candidate_name),
                );
                let Some(tool_name) =
                    router
                        .code_mode_tool_names()
                        .get(&name)
                        .filter(|tool_name| {
                            (*tool_name).clone().with_default_namespace() == candidate_name
                        })
                else {
                    continue;
                };
                let Some(tool) = router.registered_tool(tool_name) else {
                    continue;
                };
                let definitions = prepare_code_mode_tool_definitions(
                    tool.cached_runtime().map(Arc::as_ref),
                    || Cow::Owned(Arc::unwrap_or_clone(tool.spec())),
                    schema_options,
                    codex_code_mode::ToolCatalogFormat::Legacy,
                );
                let Some(definition) = definitions.iter().find(|definition| {
                    definition.tool_name.clone().with_default_namespace() == candidate_name
                }) else {
                    continue;
                };
                let mut description = definition.description.clone();
                indirect_prefixes
                    .apply_code_mode_description(&definition.tool_name, &mut description);
                tools.push(CodeModeSearchResult { name, description });
                if tools.len() == limit {
                    return Ok(tools);
                }
            }
        }
        Ok(tools)
    }

    async fn search(
        &self,
        query: &str,
        limit: usize,
        mut include: impl FnMut(&ToolSearchEntry) -> bool,
    ) -> Result<Vec<LoadableToolSpec>, FunctionCallError> {
        Ok(coalesce_loadable_tool_specs(
            self.search_entries(query)
                .await?
                .filter(|entry| include(entry))
                .take(limit)
                .map(ToolSearchEntry::to_loadable_spec),
        ))
    }

    async fn search_entries(
        &self,
        query: &str,
    ) -> Result<impl Iterator<Item = &ToolSearchEntry>, FunctionCallError> {
        let matches = if self.search_infos.is_empty() {
            Vec::new()
        } else {
            let mut index = self
                .index
                .get_or_init(|| {
                    // The blocking worker publishes independently of the searches waiting
                    // for it. The handler keeps a receiver so later searches can reuse it.
                    let (index_tx, index_rx) = watch::channel(None);
                    let search_infos = Arc::clone(&self.search_infos);
                    tokio::task::spawn_blocking(move || {
                        let index = Arc::new(ToolSearchIndex::new(&search_infos));
                        let _ = index_tx.send(Some(index));
                    });
                    index_rx
                })
                .clone();
            let index = index
                .wait_for(Option::is_some)
                .await
                .map_err(|err| {
                    FunctionCallError::Fatal(format!("tool search index task failed: {err}"))
                })?
                .clone()
                .ok_or_else(|| {
                    FunctionCallError::Fatal("tool search index task returned no index".into())
                })?;
            index.scorer.matches(&index.embedder.embed(query))
        };
        Ok(matches
            .into_iter()
            .filter_map(|result| self.search_infos.get(result.id))
            .map(|search_info| &search_info.entry))
    }
}
