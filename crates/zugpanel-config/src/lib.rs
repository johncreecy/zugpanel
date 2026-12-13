use std::collections::BTreeMap;
use std::env;
use std::fs;

use serde::Deserialize;
use zugpanel_data::CurrentValueSource;
use zugpanel_homeassistant::HomeAssistantSource;
use zugpanel_prometheus::PrometheusSource;

const CONFIG_PATH_VARIABLE: &str = "ZUGPANEL_CONFIG";
const DEFAULT_CONFIG_PATH: &str = "zugpanel.local.yaml";
const HOME_ASSISTANT_TOKEN_VARIABLE: &str = "HA_TOKEN";
const DEFAULT_COLUMNS: usize = 2;

/// The layout and datasources
pub struct Config {
    pub columns: usize,
    pub sources: Vec<Box<dyn CurrentValueSource>>,
}

/// Load from configuration yaml
pub fn load() -> Result<Config, String> {
    let path = env::var(CONFIG_PATH_VARIABLE).unwrap_or_else(|_| DEFAULT_CONFIG_PATH.to_string());

    let yaml_text = fs::read_to_string(&path)
        .map_err(|error| format!("could not read config file {path}: {error}"))?;

    let home_assistant_token = env::var(HOME_ASSISTANT_TOKEN_VARIABLE).ok();

    parse_config(&yaml_text, home_assistant_token.as_deref())
        .map_err(|message| format!("config file {path}: {message}"))
}

/// Prase the configuration yaml
pub fn parse_config(yaml_text: &str, home_assistant_token: Option<&str>) -> Result<Config, String> {
    let file_config: FileConfig =
        serde_saphyr::from_str(yaml_text).map_err(|error| format!("invalid yaml: {error}"))?;

    if file_config.layout.columns == 0 {
        return Err(String::from("layout columns must be at least 1"));
    }

    if file_config.tiles.is_empty() {
        return Err(String::from("there are no tiles"));
    }

    let mut sources = Vec::new();

    for (tile_index, tile) in file_config.tiles.iter().enumerate() {
        let tile_number = tile_index + 1;

        let source = build_source(
            tile_number,
            tile,
            &file_config.sources,
            home_assistant_token,
        )?;
        sources.push(source);
    }

    Ok(Config {
        columns: file_config.layout.columns,
        sources,
    })
}

// Setup datasource
fn build_source(
    tile_number: usize,
    tile: &FileTile,
    file_sources: &BTreeMap<String, FileSource>,
    home_assistant_token: Option<&str>,
) -> Result<Box<dyn CurrentValueSource>, String> {
    let tile_name = format!("tile {tile_number} ({})", tile.label);

    let Some(file_source) = file_sources.get(&tile.source) else {
        let defined_names: Vec<&str> = file_sources.keys().map(String::as_str).collect();
        let message = format!(
            "{tile_name}: source \"{}\" is not defined, defined sources: {}",
            tile.source,
            defined_names.join(", ")
        );
        return Err(message);
    };

    match file_source {
        FileSource::HomeAssistant { url } => {
            let Some(entity) = &tile.entity else {
                let message = format!("{tile_name}: a home assistant tile with no entity");
                return Err(message);
            };
            if tile.query.is_some() {
                let message = format!("{tile_name}: a home assistant tile with no query");
                return Err(message);
            }
            if tile.unit.is_some() {
                let message = format!(
                    "{tile_name}: a home assistant tile gets its unit from the entity, remove unit"
                );
                return Err(message);
            }
            let Some(token) = home_assistant_token else {
                let message = format!(
                    "{tile_name}: environment variable {HOME_ASSISTANT_TOKEN_VARIABLE} is not set"
                );
                return Err(message);
            };

            Ok(Box::new(HomeAssistantSource::new(
                url,
                token,
                entity,
                &tile.label,
            )))
        }

        FileSource::Prometheus { url } => {
            let Some(query) = &tile.query else {
                let message = format!("{tile_name}: a prometheus tile needs a query");
                return Err(message);
            };
            if tile.entity.is_some() {
                let message = format!("{tile_name}: a prometheus tile has no entity");
                return Err(message);
            }

            Ok(Box::new(PrometheusSource::new(
                url,
                query,
                &tile.label,
                tile.unit.as_deref(),
            )))
        }
    }
}

// Config YAML structure

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    #[serde(default)]
    layout: FileLayout,
    sources: BTreeMap<String, FileSource>,
    tiles: Vec<FileTile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLayout {
    columns: usize,
}

impl Default for FileLayout {
    fn default() -> Self {
        Self {
            columns: DEFAULT_COLUMNS,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum FileSource {
    HomeAssistant { url: String },
    Prometheus { url: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileTile {
    label: String,
    source: String,
    entity: Option<String>,
    query: Option<String>,
    unit: Option<String>,
}
