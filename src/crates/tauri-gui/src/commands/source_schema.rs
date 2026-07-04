use serde::Serialize;

use instckr_core::sources;

#[derive(Serialize)]
pub struct ParamInfo {
    pub name: String,
    pub param_type: String,
    pub required: bool,
    pub choices: Vec<String>,
    pub description: String,
    pub template_key: bool,
}

#[derive(Serialize)]
pub struct SourceSchema {
    pub kind: String,
    pub description: String,
    pub params: Vec<ParamInfo>,
}

#[tauri::command]
pub async fn get_source_schemas() -> Vec<SourceSchema> {
    sources::all_source_schemas()
        .into_iter()
        .map(|(kind, hints)| {
            let params = hints
                .iter()
                .map(|h| ParamInfo {
                    name: h.name.to_string(),
                    param_type: format!("{:?}", h.param_type),
                    required: h.required,
                    choices: h.choices.iter().map(|s| s.to_string()).collect(),
                    description: h.description.to_string(),
                    template_key: h.template_key,
                })
                .collect();
            SourceSchema {
                kind: kind.to_string(),
                description: sources::source_description_for(kind).to_string(),
                params,
            }
        })
        .collect()
}
